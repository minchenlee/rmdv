//! One text selection across reader blocks.
//!
//! Each reader text widget (`iced_selection::text::Rich`) selects inside
//! itself. [`SelectScope`] wraps the reading column: when a drag leaves the
//! text widget it started in, the scope takes over. It keeps the selection in
//! document positions (block index, text widget within the block, line,
//! grapheme), not in widget state, because virtual scrolling unmounts blocks.
//! It paints the range into every mounted text widget and copies it on ⌘C.
//!
//! [`BlockMark`] wraps each block row and tells the scope which document
//! block the text widgets under it belong to. It is a [`Transparent`]
//! wrapper, as are [`TargetMark`], the key translation around each text
//! widget (`selectable`), and the frame around a table's scroller (`render`).
//!
//! On a right press the scope reports what the reader's text holds there
//! ([`Message::ReaderContextMenu`]): the link under the pointer and the
//! selected text. The press changes no selection. [`TargetMark`] wraps a
//! reader element with its own menu items (a heading, a code block, an
//! image, a diagram) and reports it first ([`Message::ReaderTarget`]).

use crate::app::{Message, ReaderHit, ReaderTarget};
use crate::ast::{Block, BlockId};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell};
use iced::{keyboard, window, Element, Event, Length, Point, Rectangle, Size, Vector};
use iced_selection::selection::SelectionEnd;
use iced_selection::text::{Dragging, RichState};
use std::any::Any;
use std::collections::HashSet;

type TextState = RichState<Message>;

/// A position in the document: block index, text widget within the block
/// (in layout order), then line and grapheme inside that widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Pos {
    block: usize,
    sub: usize,
    line: usize,
    index: usize,
}

impl Pos {
    fn at(block: usize, sub: usize, end: SelectionEnd) -> Self {
        Self {
            block,
            sub,
            line: end.line,
            index: end.index,
        }
    }

    fn widget(self) -> (usize, usize) {
        (self.block, self.sub)
    }

    fn end(self) -> SelectionEnd {
        SelectionEnd::new(self.line, self.index)
    }
}

/// A widget that is its content: the same tree, layout, and drawing. `H`
/// says what the wrapper adds to it ([`Hooks`]).
pub struct Transparent<'a, H> {
    pub(crate) content: Element<'a, Message>,
    pub(crate) hooks: H,
}

/// What a [`Transparent`] wrapper adds to its content. Each default adds
/// nothing.
pub trait Hooks {
    /// Called before the content is operated on.
    fn operate(&mut self, _bounds: Rectangle, _operation: &mut dyn Operation) {}

    /// Called before the content is laid out in `limits`.
    fn limits(&mut self, _limits: &layout::Limits) {}

    /// Called after the content is laid out.
    fn laid_out(&mut self, _operate: Operate<'_>) {}

    /// The event the content sees in place of `event`.
    fn event(&self, _event: &Event) -> Option<Event> {
        None
    }

    /// Called after the content has handled `event`.
    fn updated(
        &mut self,
        _event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _shell: &mut Shell<'_, Message>,
        _operate: Operate<'_>,
    ) {
    }

    /// Draws over the content.
    fn draw_over(
        &self,
        _renderer: &mut iced::Renderer,
        _layout: Layout<'_>,
        _viewport: &Rectangle,
    ) {
    }
}

/// Runs an operation on the content of a [`Transparent`] wrapper.
pub type Operate<'a> = &'a mut dyn FnMut(&mut dyn Operation);

/// What [`BlockMark`] hands to [`Operation::custom`].
pub struct BlockIndex(usize);

impl Hooks for BlockIndex {
    fn operate(&mut self, bounds: Rectangle, operation: &mut dyn Operation) {
        operation.custom(None, bounds, self);
    }
}

/// Wraps a block row; transparent to layout, events, and the widget tree.
pub type BlockMark<'a> = Transparent<'a, BlockIndex>;

impl<'a> BlockMark<'a> {
    /// `index` is the block's position in the document's block list.
    pub fn new(index: usize, content: impl Into<Element<'a, Message>>) -> Self {
        Self {
            content: content.into(),
            hooks: BlockIndex(index),
        }
    }
}

/// Wraps the reading column and owns the cross-block selection.
pub struct SelectScope<'a> {
    blocks: &'a [(BlockId, Block)],
    /// Folded headings: their hidden sections are left out of a copy.
    folded: HashSet<BlockId>,
    content: Element<'a, Message>,
}

impl<'a> SelectScope<'a> {
    pub fn new(
        blocks: &'a [(BlockId, Block)],
        folded: &HashSet<BlockId>,
        content: impl Into<Element<'a, Message>>,
    ) -> Self {
        Self {
            blocks,
            folded: folded.clone(),
            content: content.into(),
        }
    }
}

#[derive(Default)]
struct State {
    /// The document the selection belongs to: block list address and length.
    doc: (usize, usize),
    /// Where the left button went down, while it is held over text.
    press: Option<Pos>,
    /// The drag has left the text widget it started in.
    crossing: bool,
    /// The selection the scope owns: anchor and focus, in either order.
    range: Option<(Pos, Pos)>,
    /// Text widgets may still show a range the scope painted.
    painted: bool,
    /// The scroll speed last published while the drag is past the
    /// viewport's top or bottom edge.
    autoscroll: Option<f32>,
    /// How the held drag selects: by word or line after a double or
    /// triple click; `None` by grapheme.
    unit: Option<Dragging>,
    /// The word or line the drag started on, as (start, end); both ends
    /// are the press for a grapheme drag.
    span: Option<(Pos, Pos)>,
    /// Shift is held: a press extends the selection.
    shift: bool,
    /// Where the last plain press put the caret; Shift+click extends from
    /// it when nothing is selected.
    caret: Option<Pos>,
}

impl State {
    fn ordered(&self) -> Option<(Pos, Pos)> {
        let (a, b) = self.range?;
        (a != b).then(|| (a.min(b), a.max(b)))
    }

    /// The scope's selection runs from `anchor` to `focus` (a Shift+click);
    /// the text widgets drop their own.
    fn extend_to(&mut self, texts: &mut Texts<'_, '_>, (anchor, focus): (Pos, Pos)) {
        texts.clear_selections();
        self.press = Some(anchor);
        self.unit = None;
        self.span = Some((anchor, anchor));
        self.crossing = true;
        self.range = Some((anchor, focus));
    }
}

/// Visits every mounted reader text widget in document order.
struct Visit<F: FnMut(usize, usize, Rectangle, &mut TextState) + Send> {
    block: Option<usize>,
    sub: usize,
    f: F,
}

impl<F: FnMut(usize, usize, Rectangle, &mut TextState) + Send> Operation for Visit<F> {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn custom(&mut self, _id: Option<&iced::widget::Id>, bounds: Rectangle, state: &mut dyn Any) {
        if let Some(BlockIndex(i)) = state.downcast_ref::<BlockIndex>() {
            self.block = Some(*i);
            self.sub = 0;
        } else if let Some(text) = state.downcast_mut::<TextState>() {
            // Text outside any marked block (none in the reader) is skipped.
            if let Some(block) = self.block {
                (self.f)(block, self.sub, bounds, text);
                self.sub += 1;
            }
        }
    }
}

/// Distance from `p` to `r`: vertical first, so the row under the pointer
/// wins over a nearer column beside it.
fn distance(p: Point, r: Rectangle) -> (f32, f32) {
    let gap = |v: f32, lo: f32, hi: f32| {
        if v < lo {
            lo - v
        } else if v > hi {
            v - hi
        } else {
            0.0
        }
    };
    (gap(p.y, r.y, r.y + r.height), gap(p.x, r.x, r.x + r.width))
}

/// The ends of the part of `start..end` that lies in the text widget
/// `here`, if any.
fn part_in(
    here: (usize, usize),
    (start, end): (Pos, Pos),
    text: &TextState,
) -> Option<(SelectionEnd, SelectionEnd)> {
    if here < start.widget() || here > end.widget() {
        return None;
    }
    let lo = if here == start.widget() {
        start.end()
    } else {
        SelectionEnd::new(0, 0)
    };
    let hi = if here == end.widget() {
        end.end()
    } else {
        text.end()
    };
    Some((lo, hi))
}

/// The scope's content, with what it takes to reach the reader text
/// widgets mounted in it.
struct Texts<'t, 'a> {
    content: &'t mut Element<'a, Message>,
    tree: &'t mut Tree,
    layout: Layout<'t>,
    renderer: &'t iced::Renderer,
}

impl Texts<'_, '_> {
    /// Calls `f` with the block, the text widget's place in it, its bounds,
    /// and its state, for every mounted text widget in document order.
    fn visit(&mut self, f: impl FnMut(usize, usize, Rectangle, &mut TextState) + Send) {
        let mut op = Visit {
            block: None,
            sub: 0,
            f,
        };
        self.content
            .as_widget_mut()
            .operate(self.tree, self.layout, self.renderer, &mut op);
    }

    /// The text position nearest to `p`, and whether `p` is inside that widget.
    fn locate(&mut self, p: Point) -> Option<(Pos, bool)> {
        let mut best: Option<((f32, f32), Pos)> = None;
        self.visit(|block, sub, bounds, text| {
            let d = distance(p, bounds);
            if best.map_or(true, |(bd, _)| d < bd) {
                best = Some((d, Pos::at(block, sub, text.position_at(p, bounds))));
            }
        });
        best.map(|(d, pos)| (pos, d == (0.0, 0.0)))
    }

    /// Every text widget drops its own selection and drag.
    fn clear_selections(&mut self) {
        self.visit(|_, _, _, text| text.clear_selection());
    }

    /// `at` moved out to the edge of its word or line in its widget (to the
    /// end when `forward`), for a word or line drag.
    fn snap(&mut self, at: Pos, unit: Dragging, forward: bool) -> Pos {
        if unit == Dragging::Grapheme {
            return at;
        }
        let mut out = at;
        self.visit(|block, sub, _, text| {
            if (block, sub) == at.widget() {
                out = Pos::at(block, sub, text.snap(at.end(), unit, forward));
            }
        });
        out
    }

    /// The held drag of the text widget `widget` (by grapheme, word, or line)
    /// and its own selection as (anchor, focus).
    fn widget_drag(&mut self, widget: (usize, usize)) -> (Option<Dragging>, Option<(Pos, Pos)>) {
        let mut out = (None, None);
        self.visit(|block, sub, _, text| {
            if (block, sub) == widget {
                let pos = |end| Pos::at(block, sub, end);
                out = (
                    text.dragging(),
                    text.selection_ends().map(|(a, f)| (pos(a), pos(f))),
                );
            }
        });
        out
    }

    /// The anchor of the first mounted text widget's own selection.
    fn own_anchor(&mut self) -> Option<Pos> {
        let mut out = None;
        self.visit(|block, sub, _, text| {
            if out.is_none() {
                out = text
                    .selection_ends()
                    .map(|(anchor, _)| Pos::at(block, sub, anchor));
            }
        });
        out
    }

    /// Shows `range` in every mounted text widget, or clears it.
    fn paint(&mut self, range: Option<(Pos, Pos)>) {
        self.visit(|block, sub, _, text| {
            let shown = range.and_then(|range| part_in((block, sub), range, text));
            text.set_external_selection(shown);
        });
    }

    /// The selected text. The two end blocks come from their mounted widgets;
    /// shown blocks in between come from the document, so it does not matter
    /// whether they are mounted. Sections under folded headings are left out.
    /// Blocks are separated by a blank line, text widgets inside one block by a
    /// line break.
    fn copy_text(
        &mut self,
        blocks: &[(BlockId, Block)],
        folded: &HashSet<BlockId>,
        (start, end): (Pos, Pos),
    ) -> String {
        let mut head: Vec<String> = Vec::new();
        let mut tail: Vec<String> = Vec::new();
        let mut seen = (false, false);
        self.visit(|block, sub, _, text| {
            if block != start.block && block != end.block {
                return;
            }
            let Some((lo, hi)) = part_in((block, sub), (start, end), text) else {
                return;
            };
            let part = text.text_between(lo, hi);
            if block == start.block {
                seen.0 = true;
                head.push(part);
            } else {
                seen.1 = true;
                tail.push(part);
            }
        });
        let whole = |i: usize| {
            blocks
                .get(i)
                .and_then(|(_, b)| crate::plain_text::block_text(b))
        };
        let mut pieces: Vec<String> = Vec::new();
        // An end block that scrolled out of the virtual window falls back to
        // its whole text.
        pieces.push(if seen.0 {
            head.join("\n")
        } else {
            whole(start.block).unwrap_or_default()
        });
        pieces.extend(
            crate::virt::display_list(blocks, folded)
                .into_iter()
                .filter(|&i| i > start.block && i < end.block)
                .filter_map(whole),
        );
        if end.block != start.block {
            pieces.push(if seen.1 {
                tail.join("\n")
            } else {
                whole(end.block).unwrap_or_default()
            });
        }
        pieces.retain(|p| !p.is_empty());
        pieces.join("\n\n")
    }

    /// What the reader's text holds at `p`: the link there, and the selected
    /// text (the scope's cross-block `range`, or one widget's own selection)
    /// with whether `p` is inside it. Nothing changes.
    fn right_press_hit(
        &mut self,
        blocks: &[(BlockId, Block)],
        folded: &HashSet<BlockId>,
        range: Option<(Pos, Pos)>,
        p: Point,
    ) -> ReaderHit {
        let mut link = None;
        let mut own: Option<(String, bool)> = None;
        self.visit(|_, _, bounds, text| {
            if link.is_none() {
                link = match text.link_at(p, bounds) {
                    Some(Message::OpenLink(url)) => Some(url),
                    _ => None,
                };
            }
            if own.is_none() {
                own = text
                    .selected_text()
                    .map(|selected| (selected, text.selection_contains(p, bounds)));
            }
        });
        let (selection, in_selection) = match range {
            Some((start, end)) => {
                let inside = self
                    .locate(p)
                    .is_some_and(|(at, over)| over && start <= at && at <= end);
                (Some(self.copy_text(blocks, folded, (start, end))), inside)
            }
            None => own.map_or((None, false), |(text, inside)| (Some(text), inside)),
        };
        ReaderHit {
            link,
            selection: selection.filter(|text| !text.is_empty()),
            in_selection,
        }
    }
}

/// Pixels per tick for each pixel the drag is past the edge.
const AUTOSCROLL_GAIN: f32 = 0.25;
/// The slowest and the fastest auto-scroll, in pixels per tick.
const AUTOSCROLL_MIN: f32 = 2.0;
const AUTOSCROLL_MAX: f32 = 60.0;

/// How fast a selection drag at height `y` scrolls the reader: negative
/// above the viewport, positive below it, `None` inside. Proportional to
/// the overshoot and rounded, so small moves publish nothing new.
fn autoscroll_speed(y: f32, viewport: &Rectangle) -> Option<f32> {
    let over = if y < viewport.y {
        y - viewport.y
    } else if y > viewport.y + viewport.height {
        y - (viewport.y + viewport.height)
    } else {
        return None;
    };
    let speed = (over.abs() * AUTOSCROLL_GAIN)
        .round()
        .clamp(AUTOSCROLL_MIN, AUTOSCROLL_MAX);
    Some(speed.copysign(over))
}

impl<'a> Widget<Message, iced::Theme, iced::Renderer> for SelectScope<'a> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let child = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(child.size(), vec![child])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(
            &mut tree.children[0],
            child_layout(layout),
            renderer,
            operation,
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let mut texts = Texts {
            content: &mut self.content,
            tree: &mut tree.children[0],
            layout: child_layout(layout),
            renderer,
        };

        let doc = (self.blocks.as_ptr() as usize, self.blocks.len());
        if state.doc != doc {
            if state.autoscroll.is_some() {
                shell.publish(Message::ReaderAutoScroll(None));
            }
            *state = State {
                doc,
                painted: state.painted,
                ..State::default()
            };
        }

        let latin = crate::selectable::latin_event(event);
        let event_seen = latin.as_ref().unwrap_or(event);
        let mut forward = true;
        let mut right_press = None;
        let mut beside_text = None;
        let mut shift_beside = None;
        let mut on_text = None;

        match event_seen {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                // Anywhere in the reader's viewport: on text, the text
                // widget selects; beside it (a margin, a gap between
                // blocks, below the end), the scope does, unless the
                // content takes the press.
                let located = cursor
                    .position()
                    .filter(|p| viewport.contains(*p))
                    .and_then(|p| texts.locate(p));
                // Shift+click extends the selection (the scope's, else a
                // text widget's, else from the caret) to the press. Inside
                // the one widget that holds it, that widget extends its own.
                // Beside the text, it waits until the content has seen the
                // press (see `shift_beside`).
                let extended = match located {
                    Some((focus, _)) if state.shift => state
                        .range
                        .map(|(anchor, _)| anchor)
                        .or_else(|| texts.own_anchor())
                        .or(state.caret)
                        .filter(|anchor| state.range.is_some() || anchor.widget() != focus.widget())
                        .map(|anchor| (anchor, focus)),
                    _ => None,
                };
                let on_text_press = located.is_some_and(|(_, inside)| inside);
                if let Some(ends) = extended.filter(|_| on_text_press) {
                    state.extend_to(&mut texts, ends);
                    forward = false;
                    shell.capture_event();
                    shell.request_redraw();
                } else if let Some(ends) = extended {
                    // Beside the text, a link, an image, a button, or a
                    // chevron takes the press first, as without Shift.
                    shift_beside = Some(ends);
                } else {
                    state.range = None;
                    state.crossing = false;
                    state.unit = None;
                    state.press = located.and_then(|(pos, inside)| inside.then_some(pos));
                    state.span = state.press.map(|pos| (pos, pos));
                    on_text = state.press;
                    beside_text = located.and_then(|(pos, inside)| (!inside).then_some(pos));
                }
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                state.shift = modifiers.shift();
            }
            // While the drag is past the viewport edge, the reader scrolls
            // under a still pointer: each frame moves the selection end too.
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Window(window::Event::RedrawRequested(_))
                if matches!(event_seen, Event::Mouse(_)) || state.autoscroll.is_some() =>
            {
                let moved = matches!(event_seen, Event::Mouse(_));
                if let (Some(anchor), Some(p)) = (state.press, cursor.land().position()) {
                    let speed = autoscroll_speed(p.y, viewport);
                    if speed != state.autoscroll {
                        state.autoscroll = speed;
                        shell.publish(Message::ReaderAutoScroll(speed));
                    }
                    // Past the edge, the selection ends on the edge line.
                    let bottom = (viewport.y + viewport.height - 1.0).max(viewport.y);
                    let p = Point::new(p.x, p.y.clamp(viewport.y, bottom));
                    if let Some((focus, _)) = texts.locate(p) {
                        // The scope also takes over a drag that scrolls:
                        // its range survives the start widget unmounting.
                        if !state.crossing && (focus.widget() != anchor.widget() || speed.is_some())
                        {
                            state.crossing = true;
                            // The widget the drag started in drops its own
                            // selection and drag; the scope owns it now.
                            texts.clear_selections();
                        }
                        // A word or line drag keeps whole words or lines:
                        // the start's word or line stays selected, and the
                        // end moves out to the edge of its own.
                        let range = state.crossing.then(|| {
                            let (lo, hi) = state.span.unwrap_or((anchor, anchor));
                            let unit = state.unit.unwrap_or(Dragging::Grapheme);
                            if focus < lo {
                                (hi, texts.snap(focus, unit, false))
                            } else {
                                (lo, texts.snap(focus, unit, true).max(hi))
                            }
                        });
                        if range.is_some() && state.range != range {
                            state.range = range;
                            shell.request_redraw();
                        }
                        if state.crossing && moved {
                            forward = false;
                        }
                    }
                }
            }
            // The window losing focus ends a drag too: its release may go
            // to another app, and a held press would start the scroll
            // again on the next move.
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Window(window::Event::Unfocused) => {
                state.press = None;
                state.crossing = false;
                if state.autoscroll.take().is_some() {
                    shell.publish(Message::ReaderAutoScroll(None));
                }
            }
            // Reported after the content, so a `TargetMark` under the
            // pointer reports its element first.
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                right_press = cursor.position_over(layout.bounds());
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) => {
                state.range = None;
            }
            // ⌘A selects the whole document (the app's select-all); the
            // cross-block range gives way to it.
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Character(c),
                modifiers,
                ..
            }) if c.as_str() == "a" && modifiers.command() => {
                state.range = None;
            }
            _ if crate::selectable::is_copy(event_seen) => {
                if let Some(range) = state.ordered() {
                    let text = texts.copy_text(self.blocks, &self.folded, range);
                    clipboard.write(iced::advanced::clipboard::Kind::Standard, text);
                    shell.capture_event();
                    return;
                }
            }
            _ => {}
        }

        if forward {
            texts.content.as_widget_mut().update(
                texts.tree,
                event,
                texts.layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }

        // A Shift press beside the text that no element took extends the
        // selection to the nearest text position.
        if let Some(ends) = shift_beside {
            if !shell.is_event_captured() {
                state.extend_to(&mut texts, ends);
                shell.capture_event();
                shell.request_redraw();
            }
        }
        // A press beside the text that no element took (a link, an image,
        // a button, a chevron, a diagram) starts the scope's own selection
        // at the nearest text position.
        if let Some(pos) = beside_text {
            if !shell.is_event_captured() {
                state.press = Some(pos);
                state.span = Some((pos, pos));
                state.crossing = true;
                state.range = Some((pos, pos));
                state.caret = Some(pos);
            }
        }
        // A press on text: the widget there has chosen how its drag
        // selects (a double click selects a word, a triple click a line)
        // and what it selected first; a drag across blocks keeps both.
        if let Some(at) = on_text {
            state.caret = Some(at);
            let (unit, ends) = texts.widget_drag(at.widget());
            state.unit = unit;
            match (unit, ends) {
                (Some(Dragging::Word | Dragging::Line), Some((a, f))) => {
                    state.span = Some((a.min(f), a.max(f)));
                }
                // Shift+click inside the widget that holds the selection:
                // the drag goes on from that selection's anchor.
                (_, Some((anchor, _))) => {
                    state.press = Some(anchor);
                    state.span = Some((anchor, anchor));
                }
                _ => {}
            }
        }

        if let Some(p) = right_press {
            let hit = texts.right_press_hit(self.blocks, &self.folded, state.ordered(), p);
            shell.publish(Message::ReaderContextMenu(hit));
            shell.capture_event();
        }

        // Paint after every event while a range exists, so blocks mounted by
        // scrolling show it too; clear once after it goes away.
        let range = state.ordered();
        if range.is_some() || state.painted {
            texts.paint(range);
            state.painted = range.is_some();
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let inner = self.content.as_widget().mouse_interaction(
            &tree.children[0],
            child_layout(layout),
            cursor,
            viewport,
            renderer,
        );
        if inner != mouse::Interaction::None {
            return inner;
        }
        // A press anywhere in the reader starts a selection, so the
        // margins and the gaps between blocks show the text cursor too.
        let dragging = tree.state.downcast_ref::<State>().press.is_some();
        if dragging || cursor.position().is_some_and(|p| viewport.contains(p)) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            child_layout(layout),
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            child_layout(layout),
            renderer,
            viewport,
            translation,
        )
    }
}

fn child_layout(layout: Layout<'_>) -> Layout<'_> {
    layout.children().next().expect("SelectScope has one child")
}

impl<'a> From<SelectScope<'a>> for Element<'a, Message> {
    fn from(w: SelectScope<'a>) -> Self {
        Element::new(w)
    }
}

impl<H: Hooks> Widget<Message, iced::Theme, iced::Renderer> for Transparent<'_, H> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.hooks.limits(limits);
        let node = self.content.as_widget_mut().layout(tree, renderer, limits);
        self.hooks.laid_out(&mut |operation| {
            self.content
                .as_widget_mut()
                .operate(tree, Layout::new(&node), renderer, operation);
        });
        node
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.hooks.operate(layout.bounds(), operation);
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let seen = self.hooks.event(event);
        self.content.as_widget_mut().update(
            tree,
            seen.as_ref().unwrap_or(event),
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        self.hooks
            .updated(event, layout, cursor, shell, &mut |operation| {
                self.content
                    .as_widget_mut()
                    .operate(tree, layout, renderer, operation);
            });
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
        self.hooks.draw_over(renderer, layout, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

impl<'a, H: Hooks + 'a> From<Transparent<'a, H>> for Element<'a, Message> {
    fn from(w: Transparent<'a, H>) -> Self {
        Element::new(w)
    }
}

/// Builds the description of a [`TargetMark`]'s element.
pub struct Target<'a>(Box<dyn Fn() -> ReaderTarget + 'a>);

impl Hooks for Target<'_> {
    fn updated(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        shell: &mut Shell<'_, Message>,
        _operate: Operate<'_>,
    ) {
        if matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))
        ) && cursor.is_over(layout.bounds())
        {
            shell.publish(Message::ReaderTarget((self.0)()));
        }
    }
}

/// Wraps a reader element that has its own context menu items; transparent
/// to layout, events, and the widget tree. On a right press over it, it
/// reports its element after its content; the innermost mark reports first.
pub type TargetMark<'a> = Transparent<'a, Target<'a>>;

impl<'a> TargetMark<'a> {
    /// `target` builds the element's description; it runs only on a right
    /// press, so a rebuild of the view copies nothing.
    pub fn new(
        target: impl Fn() -> ReaderTarget + 'a,
        content: impl Into<Element<'a, Message>>,
    ) -> Self {
        Self {
            content: content.into(),
            hooks: Target(Box::new(target)),
        }
    }
}
