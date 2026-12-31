//! The [`Surface`] widget: draws a [`View`]'s text rows itself and embeds
//! the reader's widgets for the other rows.
//!
//! Embedded rows exist as child widgets only while they are in the
//! viewport band ([`View::band`]). The owner builds them in `view()` and
//! passes them with [`Surface::embed`]. Child widget state is kept by row
//! key (see [`super::embed`]), so a child keeps its state while the band
//! slides, as `KeyedBody` does for the reader.

use super::embed;
use super::input::{self, KeyOutcome};
use super::rows::{Level, Marker, RowContent, RowKey};
use super::text_layout::{self, Deco};
use super::view::{Action, CodeHit, Edit, Pos, TableGrip, TextPos, View, CODE_HEADER_H};
use iced::advanced::graphics::text::{Raw, Renderer as _};
use iced::advanced::text::Renderer as _;
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell};
use iced::{keyboard, Color, Element, Event, Length, Point, Rectangle, Size, Vector};
use std::time::{Duration, Instant};

/// Half period of the caret blink.
pub const BLINK: Duration = Duration::from_millis(530);
/// Width of the scroll bar's hit strip at the right edge.
const SCROLLBAR_HIT: f32 = 12.0;
const SCROLLBAR_W: f32 = 6.0;
const SCROLLBAR_MIN: f32 = 24.0;
const DRAG_THRESHOLD: f32 = 4.0;
const AUTO_SCROLL_EDGE: f32 = 36.0;
const AUTO_SCROLL_STEP: f32 = 10.0;

pub struct Surface<'a, Message> {
    view: &'a View,
    keys: Vec<RowKey>,
    children: Vec<Element<'a, Message>>,
    on_action: Box<dyn Fn(Action) -> Message + 'a>,
    /// `None`: the scroll bar is always drawn. `Some(recent)`: as the
    /// reader's, only while `recent` (a scroll just happened), hovered, or
    /// dragged.
    bar_recent: Option<bool>,
    pinned_selection: Option<(TextPos, TextPos)>,
}

impl<'a, Message> Surface<'a, Message> {
    pub fn new(view: &'a View, on_action: impl Fn(Action) -> Message + 'a) -> Self {
        Self {
            view,
            keys: Vec::new(),
            children: Vec::new(),
            on_action: Box::new(on_action),
            bar_recent: None,
            pinned_selection: None,
        }
    }

    /// Hides the scroll bar at rest, as the reader does: it shows while
    /// `recently_scrolled`, hovered, or dragged.
    pub fn scroll_bar_at_rest_hidden(mut self, recently_scrolled: bool) -> Self {
        self.bar_recent = Some(recently_scrolled);
        self
    }

    /// Draws a static selection highlight while the view has no active
    /// selection (for example, while the ⌘K link field holds focus).
    pub fn pinned_selection(mut self, start: TextPos, end: TextPos) -> Self {
        self.pinned_selection = Some((start, end));
        self
    }

    /// The child widget of embedded row `key`. Pass one for every key in
    /// [`View::band`]; others are ignored by layout.
    pub fn embed(mut self, key: RowKey, child: impl Into<Element<'a, Message>>) -> Self {
        self.keys.push(key);
        self.children.push(child.into());
        self
    }
}

#[derive(Clone, Debug)]
struct HandleDrag {
    source: RowKey,
    start: Point,
    moved: bool,
    before: Option<RowKey>,
    line_x: f32,
    line_y: f32,
    depth: Option<usize>,
}

/// A press on a table row's grip: a click opens the row's menu, a drag
/// moves the row.
struct RowDrag {
    key: RowKey,
    from: usize,
    start: Point,
    moved: bool,
    /// The row it would go before, and the y of the line that shows it.
    slot: Option<(usize, f32)>,
}

/// A press on a table column's grip: a click opens the column's menu, a drag
/// moves the column.
struct ColDrag {
    key: RowKey,
    from: usize,
    start: Point,
    moved: bool,
    /// The column it would go before, and the x of the line that shows it.
    slot: Option<(usize, f32)>,
}

pub(crate) struct State {
    pub focused: bool,
    dragging: bool,
    /// Grab offset inside the scroll bar thumb while it is dragged.
    bar_grab: Option<f32>,
    /// The pointer is over the scroll bar strip.
    bar_hover: bool,
    /// The wide table whose scroll bar thumb is dragged, and the grab
    /// offset inside the thumb.
    table_grab: Option<(RowKey, f32)>,
    pub preedit: Option<iced::advanced::input_method::Preedit>,
    last_click: Option<mouse::Click>,
    pub keys: Vec<RowKey>,
    blink_start: Option<Instant>,
    pub blink_on: bool,
    seen_epoch: u64,
    /// The keyboard modifiers last reported (⌘-click opens a link).
    modifiers: keyboard::Modifiers,
    hover_row: Option<RowKey>,
    hover_handle: Option<RowKey>,
    hover_chevron: Option<RowKey>,
    hover_code: Option<CodeHit>,
    /// The change whose mark is under the pointer.
    hover_change: Option<usize>,
    hover_link: Option<std::sync::Arc<str>>,
    hover_task: Option<RowKey>,
    /// The table whose add-column bar is under the pointer.
    hover_add: Option<RowKey>,
    /// The table whose bottom add-row bar is under the pointer.
    hover_add_row: Option<RowKey>,
    /// The table cell under the pointer (its grips show) and the grip.
    hover_cell: Option<(RowKey, usize, usize)>,
    hover_grip: Option<(RowKey, TableGrip)>,
    row_drag: Option<RowDrag>,
    col_drag: Option<ColDrag>,
    handle_drag: Option<HandleDrag>,
    cursor_pos: Option<Point>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            focused: false,
            dragging: false,
            bar_grab: None,
            bar_hover: false,
            table_grab: None,
            preedit: None,
            last_click: None,
            keys: Vec::new(),
            blink_start: None,
            blink_on: true,
            seen_epoch: 0,
            modifiers: keyboard::Modifiers::empty(),
            hover_row: None,
            hover_handle: None,
            hover_chevron: None,
            hover_code: None,
            hover_change: None,
            hover_link: None,
            hover_task: None,
            hover_add: None,
            hover_add_row: None,
            hover_cell: None,
            hover_grip: None,
            row_drag: None,
            col_drag: None,
            handle_drag: None,
            cursor_pos: None,
        }
    }
}

fn thumb(view: &View, bounds: Rectangle) -> Option<Rectangle> {
    let inner = view.0.borrow();
    let h = bounds.height;
    if inner.total <= h + 0.5 {
        return None;
    }
    let len = (h * h / inner.total).max(SCROLLBAR_MIN).min(h);
    let y = (inner.scroll / inner.max_scroll()).clamp(0.0, 1.0) * (h - len);
    Some(Rectangle::new(
        Point::new(bounds.x + bounds.width - SCROLLBAR_W - 3.0, bounds.y + y),
        Size::new(SCROLLBAR_W, len),
    ))
}

/// The state a wide table reports to widget operations. They look for
/// tables that scroll sideways; none moves one.
struct TableScroll;

impl iced::advanced::widget::operation::Scrollable for TableScroll {
    fn snap_to(&mut self, _: iced::widget::scrollable::RelativeOffset<Option<f32>>) {}
    fn scroll_to(&mut self, _: iced::widget::scrollable::AbsoluteOffset<Option<f32>>) {}
    fn scroll_by(
        &mut self,
        _: iced::widget::scrollable::AbsoluteOffset,
        _: Rectangle,
        _: Rectangle,
    ) {
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Surface<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            keys: self.keys.clone(),
            ..State::default()
        })
    }

    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<State>();
        if state.keys != self.keys {
            embed::reorder_by_keys(&mut tree.children, &state.keys, &self.keys);
            state.keys.clone_from(&self.keys);
        }
        tree.diff_children(&self.children);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.max();
        self.view.set_size(size);
        // Measure the children, then place every row again with the
        // measured heights (a height change above the viewport moves the
        // scroll so the screen does not jump).
        let mut nodes = Vec::with_capacity(self.children.len());
        let mut changed = false;
        for ((key, child), child_tree) in self
            .keys
            .iter()
            .zip(&mut self.children)
            .zip(&mut tree.children)
        {
            let Some(i) = self.view.index_of(*key) else {
                nodes.push(None);
                continue;
            };
            let width = self.view.0.borrow().row_width(i);
            let child_limits = layout::Limits::with_compression(
                Size::ZERO,
                Size::new(width, f32::INFINITY),
                Size::new(false, true),
            );
            let node = child
                .as_widget_mut()
                .layout(child_tree, renderer, &child_limits);
            changed |= self
                .view
                .0
                .borrow_mut()
                .measure_embed(i, node.size().height);
            nodes.push(Some((i, node)));
        }
        if changed {
            self.view.set_size(size);
        }
        let inner = self.view.0.borrow();
        let children = nodes
            .into_iter()
            .map(|n| match n {
                Some((i, node)) => {
                    let row = &inner.rows[i];
                    node.move_to(Point::new(inner.row_x(i), row.top - inner.scroll))
                }
                None => layout::Node::new(Size::ZERO).move_to(Point::new(-1.0e6, -1.0e6)),
            })
            .collect();
        layout::Node::with_children(size, children)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        let bounds = layout.bounds();
        operation.container(None, bounds);
        operation.traverse(&mut |operation| {
            // The wide tables the surface draws, as the scrollables they
            // are: the swipe probe leaves a sideways gesture to them.
            for (shown, width, x) in self.view.wide_tables() {
                let shown = shown + Vector::new(bounds.x, bounds.y);
                let Some(shown) = shown.intersection(&bounds) else {
                    continue;
                };
                operation.scrollable(
                    None,
                    shown,
                    Rectangle { width, ..shown },
                    Vector::new(x, 0.0),
                    &mut TableScroll,
                );
                operation.traverse(&mut |_| {});
            }
            for ((child, state), layout) in self
                .children
                .iter_mut()
                .zip(&mut tree.children)
                .zip(layout.children())
            {
                child
                    .as_widget_mut()
                    .operate(state, layout, renderer, operation);
            }
        });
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
        let bounds = layout.bounds();
        self.view.set_surface_origin(bounds.position());
        let editing = self.view.editing();
        let keyboard_event = matches!(event, Event::Keyboard(_) | Event::InputMethod(_));
        // A widget before the surface (the find field, an overlay's input)
        // took the key: it is not the surface's.
        if keyboard_event && shell.is_event_captured() {
            return;
        }
        let local = |p: Point| Point::new(p.x - bounds.x, p.y - bounds.y);
        let publish = |shell: &mut Shell<'_, Message>, action: Action| {
            shell.publish((self.on_action)(action));
        };
        let is_press = matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)));
        let on_bar = cursor
            .position_over(bounds)
            .is_some_and(|p| p.x >= bounds.x + bounds.width - SCROLLBAR_HIT);
        // Active handle drag captures Escape before children or surface key handling,
        // and owns pointer events so dragging over embedded widgets stays smooth.
        if (tree.state.downcast_ref::<State>().row_drag.is_some()
            || tree.state.downcast_ref::<State>().col_drag.is_some())
            && matches!(
                event,
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                })
            )
        {
            let s = tree.state.downcast_mut::<State>();
            s.row_drag = None;
            s.col_drag = None;
            shell.request_redraw();
            shell.capture_event();
            return;
        }
        if tree.state.downcast_ref::<State>().handle_drag.is_some()
            && matches!(
                event,
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                })
            )
        {
            tree.state.downcast_mut::<State>().handle_drag = None;
            shell.request_redraw();
            shell.capture_event();
            return;
        }
        if matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
        ) && !on_bar
        {
            if let Some(p) = cursor.position_over(bounds) {
                let lp = local(p);
                if let Some(hit) = self.view.0.borrow().code_header_hit(lp) {
                    match hit {
                        CodeHit::Toggle(key) => publish(shell, Action::ToggleCode(key)),
                        CodeHit::Copy(key) => publish(shell, Action::CopyCode(key)),
                        CodeHit::Lang(key) => publish(shell, Action::OpenCodeLang(key)),
                    }
                    shell.capture_event();
                    return;
                }
                let (change, chev, handle, add, add_row) = {
                    let inner = self.view.0.borrow();
                    (
                        inner.change_at(lp),
                        inner.chevron_at(lp),
                        if editing { inner.handle_at(lp) } else { None },
                        if editing {
                            inner.table_add_at(lp)
                        } else {
                            None
                        },
                        if editing {
                            inner.table_add_row_at(lp)
                        } else {
                            None
                        },
                    )
                };
                let grip = if editing {
                    self.view.0.borrow().table_grip_at(lp)
                } else {
                    None
                };
                match grip {
                    Some((key, TableGrip::Row(row)))
                        if tree.state.downcast_ref::<State>().modifiers.shift() =>
                    {
                        publish(shell, Action::TableRowGripShift { key, row });
                        shell.capture_event();
                        return;
                    }
                    Some((key, TableGrip::Row(from))) => {
                        let s = tree.state.downcast_mut::<State>();
                        s.focused = true;
                        s.row_drag = Some(RowDrag {
                            key,
                            from,
                            start: lp,
                            moved: false,
                            slot: None,
                        });
                        shell.capture_event();
                        return;
                    }
                    Some((key, TableGrip::Col(from))) => {
                        let s = tree.state.downcast_mut::<State>();
                        s.focused = true;
                        s.col_drag = Some(ColDrag {
                            key,
                            from,
                            start: lp,
                            moved: false,
                            slot: None,
                        });
                        shell.capture_event();
                        return;
                    }
                    None => {}
                }
                if let Some(change) = change {
                    publish(shell, Action::Change(change));
                    shell.capture_event();
                    return;
                }
                if let Some(key) = add {
                    publish(shell, Action::TableAddColumn(key));
                    shell.capture_event();
                    return;
                }
                if let Some(key) = add_row {
                    publish(shell, Action::TableAddRow(key));
                    shell.capture_event();
                    return;
                }
                if let Some(key) = chev {
                    publish(shell, Action::ToggleFold(key));
                    shell.capture_event();
                    return;
                }
                if let Some(key) = handle {
                    let s = tree.state.downcast_mut::<State>();
                    s.focused = true;
                    s.handle_drag = Some(HandleDrag {
                        source: key,
                        start: lp,
                        moved: false,
                        before: None,
                        line_x: self.view.column_x(),
                        line_y: lp.y,
                        depth: None,
                    });
                    shell.capture_event();
                    return;
                }
            }
        }
        if editing
            && matches!(
                event,
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))
            )
        {
            if let Some(p) = cursor.position_over(bounds) {
                publish(shell, Action::RightPress { at: local(p) });
                shell.capture_event();
                return;
            }
        }
        // The children see the event first, except keys while the surface
        // has a caret (the caret owns typing), a press on the scroll bar,
        // and pointer events while the surface drags (a selection, handle or
        // thumb). Other pointer events still reach the children, so a
        // child's own drag that crosses the bar strip goes on.
        let surface_owns_keys = keyboard_event && editing;
        let dragging = {
            let s = tree.state.downcast_ref::<State>();
            s.dragging
                || s.bar_grab.is_some()
                || s.table_grab.is_some()
                || s.handle_drag.is_some()
                || s.row_drag.is_some()
                || s.col_drag.is_some()
        };
        let surface_owns_pointer =
            matches!(event, Event::Mouse(_)) && ((on_bar && is_press) || dragging);
        if !surface_owns_keys && !surface_owns_pointer {
            let clip = bounds.intersection(viewport).unwrap_or(bounds);
            for ((child, state), child_layout) in self
                .children
                .iter_mut()
                .zip(&mut tree.children)
                .zip(layout.children())
            {
                child.as_widget_mut().update(
                    state,
                    event,
                    child_layout,
                    cursor,
                    renderer,
                    clipboard,
                    shell,
                    &clip,
                );
                if shell.is_event_captured() {
                    // A child took a press: track double-clicks on embedded
                    // rows (e.g. HTML/opaque blocks whose rendered text is
                    // selectable) so a double-click still opens their source
                    // editor, while single presses leave the surface unfocused
                    // (spec 6.1).
                    if is_press {
                        let s = tree.state.downcast_mut::<State>();
                        if matches!(
                            event,
                            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                        ) {
                            if let Some(p) = cursor.position_over(bounds) {
                                let click = mouse::Click::new(p, mouse::Button::Left, s.last_click);
                                let clicks = match click.kind() {
                                    mouse::click::Kind::Single => 1,
                                    mouse::click::Kind::Double => 2,
                                    mouse::click::Kind::Triple => 3,
                                };
                                s.last_click = Some(click);
                                if clicks == 2 {
                                    publish(
                                        shell,
                                        Action::Press {
                                            at: local(p),
                                            clicks: 2,
                                            command: s.modifiers.command(),
                                            shift: s.modifiers.shift(),
                                        },
                                    );
                                    return;
                                }
                            }
                        }
                        s.focused = false;
                        if editing {
                            shell.publish((self.on_action)(Action::Escape));
                        }
                    }
                    return;
                }
            }
        }

        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(p) = cursor.position_over(bounds) else {
                    // A press elsewhere in the window ends editing, so no
                    // caret is left that no key can reach.
                    state.focused = false;
                    if editing {
                        publish(shell, Action::Escape);
                    }
                    return;
                };
                state.focused = true;
                if on_bar {
                    if let Some(t) = thumb(self.view, bounds) {
                        let grab = if t.contains(Point::new(t.center_x(), p.y)) {
                            p.y - t.y
                        } else {
                            t.height / 2.0
                        };
                        state.bar_grab = Some(grab);
                        let y = self.bar_scroll(bounds, p.y - grab, t.height);
                        publish(shell, Action::ScrollTo(y));
                    }
                    shell.capture_event();
                    return;
                }
                let lp = local(p);
                let grab = {
                    let inner = self.view.0.borrow();
                    inner
                        .table_bar_at(lp)
                        .and_then(|i| Some((inner.rows[i].spec.key, inner.table_thumb(i)?)))
                };
                if let Some((key, t)) = grab {
                    let on_thumb = lp.x >= t.x && lp.x < t.x + t.width;
                    let grab = if on_thumb { lp.x - t.x } else { t.width / 2.0 };
                    state.table_grab = Some((key, grab));
                    if let Some(dx) = self.view.table_thumb_to(key, lp.x - grab) {
                        publish(shell, Action::ScrollTable { key, dx });
                    }
                    shell.capture_event();
                    return;
                }
                state.dragging = true;
                let click = mouse::Click::new(p, mouse::Button::Left, state.last_click);
                let clicks = match click.kind() {
                    mouse::click::Kind::Single => 1,
                    mouse::click::Kind::Double => 2,
                    mouse::click::Kind::Triple => 3,
                };
                state.last_click = Some(click);
                publish(
                    shell,
                    Action::Press {
                        at: local(p),
                        clicks,
                        command: state.modifiers.command(),
                        shift: state.modifiers.shift(),
                    },
                );
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                let mut changed = state.bar_hover
                    || state.hover_row.is_some()
                    || state.hover_handle.is_some()
                    || state.hover_chevron.is_some()
                    || state.hover_code.is_some()
                    || state.hover_change.is_some()
                    || state.hover_task.is_some()
                    || state.hover_add.is_some()
                    || state.hover_cell.is_some()
                    || state.hover_grip.is_some();
                state.bar_hover = false;
                state.hover_row = None;
                state.hover_handle = None;
                state.hover_chevron = None;
                state.hover_code = None;
                state.hover_change = None;
                state.hover_task = None;
                state.hover_add = None;
                state.hover_cell = None;
                state.hover_grip = None;
                if state.hover_link.take().is_some() {
                    publish(shell, Action::HoverLink(None));
                    changed = true;
                }
                if !state.dragging && state.handle_drag.is_none() {
                    state.cursor_pos = None;
                }
                if changed {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if state.bar_hover != on_bar {
                    state.bar_hover = on_bar;
                    if self.bar_recent.is_some() {
                        shell.request_redraw();
                    }
                }
                let lp = local(*position);
                state.cursor_pos =
                    (bounds.contains(*position) || state.handle_drag.is_some() || state.dragging)
                        .then_some(lp);
                if let Some(grab) = state.bar_grab {
                    if let Some(t) = thumb(self.view, bounds) {
                        let y = self.bar_scroll(bounds, position.y - grab, t.height);
                        publish(shell, Action::ScrollTo(y));
                    }
                } else if let Some((key, grab)) = state.table_grab {
                    if let Some(dx) = self.view.table_thumb_to(key, lp.x - grab) {
                        publish(shell, Action::ScrollTable { key, dx });
                    }
                } else if let Some(drag) = state.row_drag.as_mut() {
                    if (lp.y - drag.start.y).abs() >= DRAG_THRESHOLD {
                        drag.moved = true;
                    }
                    if drag.moved {
                        drag.slot = self.view.table_row_slot(drag.key, lp.y);
                        shell.request_redraw();
                    }
                } else if let Some(drag) = state.col_drag.as_mut() {
                    if (lp.x - drag.start.x).abs() >= DRAG_THRESHOLD {
                        drag.moved = true;
                    }
                    if drag.moved {
                        drag.slot = self.view.table_col_slot(drag.key, lp.x);
                        shell.request_redraw();
                    }
                } else if let Some(drag) = state.handle_drag.as_mut() {
                    let slot = self.view.drop_slot_at(lp);
                    let dist = (lp.x - drag.start.x).hypot(lp.y - drag.start.y);
                    if dist >= DRAG_THRESHOLD {
                        drag.moved = true;
                    }
                    if drag.moved {
                        drag.before = slot.before;
                        drag.line_x = slot.line_x;
                        drag.line_y = slot.line_y;
                        drag.depth = slot.depth;
                        shell.request_redraw();
                    }
                } else if state.dragging {
                    publish(shell, Action::Drag(lp));
                } else {
                    let new_code_hit = if bounds.contains(*position) && !on_bar {
                        self.view.0.borrow().code_header_hit(lp)
                    } else {
                        None
                    };
                    if state.hover_code != new_code_hit {
                        state.hover_code = new_code_hit;
                        shell.request_redraw();
                    }
                    let (
                        new_row,
                        new_handle,
                        new_chevron,
                        new_add,
                        new_add_row,
                        new_link,
                        new_task,
                    ) = if bounds.contains(*position) && !on_bar {
                        let inner = self.view.0.borrow();
                        let chev = inner.chevron_at(lp);
                        let add = if editing {
                            inner.table_add_at(lp)
                        } else {
                            None
                        };
                        let add_row = if editing {
                            inner.table_add_row_at(lp)
                        } else {
                            None
                        };
                        // The add bars sit just outside the table: over either
                        // of them, its table stays the hovered row.
                        let row = add.or(add_row).or_else(|| inner.gutter_row_at(lp));
                        let handle = if editing { inner.handle_at(lp) } else { None };
                        let link = inner.link_under(lp);
                        let task = inner.task_box_under(lp);
                        (row, handle, chev, add, add_row, link, task)
                    } else {
                        (None, None, None, None, None, None, None)
                    };
                    if state.hover_link != new_link {
                        state.hover_link = new_link.clone();
                        publish(shell, Action::HoverLink(new_link.map(|u| (u, *position))));
                    }
                    let new_change = (bounds.contains(*position) && !on_bar)
                        .then(|| self.view.0.borrow().change_at(lp))
                        .flatten();
                    if state.hover_change != new_change {
                        state.hover_change = new_change;
                        shell.request_redraw();
                    }
                    let (new_cell, new_grip) = if editing && bounds.contains(*position) && !on_bar {
                        let inner = self.view.0.borrow();
                        (inner.table_cell_at(lp), inner.table_grip_at(lp))
                    } else {
                        (None, None)
                    };
                    if state.hover_cell != new_cell || state.hover_grip != new_grip {
                        state.hover_cell = new_cell;
                        state.hover_grip = new_grip;
                        shell.request_redraw();
                    }
                    if state.hover_row != new_row
                        || state.hover_handle != new_handle
                        || state.hover_chevron != new_chevron
                        || state.hover_add != new_add
                        || state.hover_add_row != new_add_row
                        || state.hover_task != new_task
                    {
                        state.hover_row = new_row;
                        state.hover_handle = new_handle;
                        state.hover_chevron = new_chevron;
                        state.hover_add = new_add;
                        state.hover_add_row = new_add_row;
                        state.hover_task = new_task;
                        shell.request_redraw();
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.bar_grab = None;
                if state.table_grab.take().is_some() {
                    shell.request_redraw();
                }
                if let Some(drag) = state.row_drag.take() {
                    let key = drag.key;
                    match drag.slot.filter(|_| drag.moved) {
                        Some((before, _)) => publish(
                            shell,
                            Action::TableMoveRow {
                                key,
                                from: drag.from,
                                before,
                            },
                        ),
                        None if drag.moved => {}
                        None => publish(
                            shell,
                            Action::TableGrip {
                                key,
                                grip: TableGrip::Row(drag.from),
                            },
                        ),
                    }
                    shell.request_redraw();
                    shell.capture_event();
                    return;
                }
                if let Some(drag) = state.col_drag.take() {
                    let key = drag.key;
                    match drag.slot.filter(|_| drag.moved) {
                        Some((before, _)) => publish(
                            shell,
                            Action::TableMoveCol {
                                key,
                                from: drag.from,
                                before,
                            },
                        ),
                        None if drag.moved => {}
                        None => publish(
                            shell,
                            Action::TableGrip {
                                key,
                                grip: TableGrip::Col(drag.from),
                            },
                        ),
                    }
                    shell.request_redraw();
                    shell.capture_event();
                    return;
                }
                if let Some(drag) = state.handle_drag.take() {
                    if drag.moved {
                        let (before, depth) = state
                            .cursor_pos
                            .map(|lp| self.view.drop_slot_at(lp))
                            .map_or((drag.before, drag.depth), |s| (s.before, s.depth));
                        publish(
                            shell,
                            Action::DropUnit {
                                source: drag.source,
                                before,
                                depth,
                            },
                        );
                    } else {
                        publish(
                            shell,
                            Action::OpenBlockMenu {
                                key: drag.source,
                                at: drag.start,
                            },
                        );
                    }
                    shell.request_redraw();
                    shell.capture_event();
                    return;
                }
                if state.dragging {
                    state.dragging = false;
                    publish(shell, Action::Release);
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                // A sideways gesture over a table wider than the page moves
                // the table. macOS itself turns ⇧ and a mouse wheel into one.
                let sideways = |x: f32, y: f32| {
                    let shift = !cfg!(target_os = "macos") && state.modifiers.shift();
                    if shift {
                        (x == 0.0 && y != 0.0).then_some(y)
                    } else {
                        (x.abs() > y.abs()).then_some(x)
                    }
                };
                let dx = match *delta {
                    mouse::ScrollDelta::Lines { x, y } => {
                        sideways(x, y).map(|x| -x * super::view::WHEEL_LINE)
                    }
                    mouse::ScrollDelta::Pixels { x, y } => sideways(x, y).map(|x| -x),
                };
                let table = dx.zip(cursor.position().and_then(|p| {
                    let inner = self.view.0.borrow();
                    inner
                        .wide_table_at(local(p))
                        .map(|i| inner.rows[i].spec.key)
                }));
                if let Some((dx, key)) = table {
                    publish(shell, Action::ScrollTable { key, dx });
                    shell.capture_event();
                    return;
                }
                let dy = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => {
                        if *y == 0.0 {
                            return;
                        }
                        Action::wheel(*y)
                    }
                    mouse::ScrollDelta::Pixels { y, .. } => {
                        if *y == 0.0 {
                            return;
                        }
                        Action::Scroll(-*y)
                    }
                };
                publish(shell, dy);
                shell.capture_event();
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                state.modifiers = *m;
            }
            Event::Keyboard(keyboard::Event::KeyPressed { .. }) if editing => {
                let Event::Keyboard(key_event) = event else {
                    return;
                };
                match input::from_event(key_event) {
                    KeyOutcome::Action(action) => {
                        publish(shell, action);
                        shell.capture_event();
                    }
                    KeyOutcome::Copy => {
                        if let Some(text) = self.view.selection_text() {
                            clipboard.write(iced::advanced::clipboard::Kind::Standard, text);
                            publish(shell, Action::Copy);
                        }
                        shell.capture_event();
                    }
                    KeyOutcome::Cut => {
                        if let Some(text) = self.view.selection_text() {
                            clipboard.write(iced::advanced::clipboard::Kind::Standard, text);
                            publish(shell, Action::Edit(Edit::Cut));
                        }
                        shell.capture_event();
                    }
                    KeyOutcome::Paste => {
                        // X11 answers with an empty text when there is none.
                        if let Some(text) = clipboard
                            .read(iced::advanced::clipboard::Kind::Standard)
                            .filter(|text| !text.is_empty())
                        {
                            publish(shell, Action::Edit(Edit::Paste(text)));
                        } else {
                            publish(shell, Action::PasteImage);
                        }
                        shell.capture_event();
                    }
                    KeyOutcome::Ignore => {}
                }
            }
            Event::InputMethod(ime) if editing => {
                use iced::advanced::input_method::{Event as Ime, Preedit};
                match ime {
                    Ime::Opened | Ime::Closed => state.preedit = None,
                    Ime::Preedit(content, selection) => {
                        state.preedit = (!content.is_empty()).then(|| Preedit {
                            content: content.clone(),
                            selection: selection.clone(),
                            text_size: None,
                        });
                    }
                    Ime::Commit(text) => {
                        state.preedit = None;
                        if !text.is_empty() {
                            publish(shell, Action::Edit(Edit::Insert(text.clone())));
                        }
                    }
                }
                shell.request_redraw();
                shell.capture_event();
            }
            Event::Window(iced::window::Event::Unfocused) => {
                if state.row_drag.take().is_some()
                    || state.col_drag.take().is_some()
                    || state.handle_drag.take().is_some()
                {
                    shell.request_redraw();
                }
                state.dragging = false;
                state.bar_grab = None;
                state.table_grab = None;
                state.preedit = None;
            }
            Event::Window(iced::window::Event::RedrawRequested(now)) => {
                if state.dragging {
                    if let Some(lp) = state.cursor_pos {
                        let max_scroll = self.view.0.borrow().max_scroll();
                        let cur_scroll = self.view.scroll();
                        if lp.y < AUTO_SCROLL_EDGE && cur_scroll > 0.0 {
                            let speed = ((AUTO_SCROLL_EDGE - lp.y) / AUTO_SCROLL_EDGE)
                                .clamp(0.4, 3.0)
                                * AUTO_SCROLL_STEP;
                            publish(shell, Action::Scroll(-speed));
                            publish(shell, Action::Drag(lp));
                            shell.request_redraw();
                        } else if lp.y > bounds.height - AUTO_SCROLL_EDGE && cur_scroll < max_scroll
                        {
                            let speed = ((lp.y - (bounds.height - AUTO_SCROLL_EDGE))
                                / AUTO_SCROLL_EDGE)
                                .clamp(0.4, 3.0)
                                * AUTO_SCROLL_STEP;
                            publish(shell, Action::Scroll(speed));
                            publish(shell, Action::Drag(lp));
                            shell.request_redraw();
                        }
                    }
                }
                if state.handle_drag.as_ref().is_some_and(|d| d.moved) {
                    if let Some(lp) = state.cursor_pos {
                        let slot = self.view.drop_slot_at(lp);
                        if let Some(drag) = state.handle_drag.as_mut() {
                            if drag.before != slot.before
                                || (drag.line_x - slot.line_x).abs() > 0.01
                                || (drag.line_y - slot.line_y).abs() > 0.01
                                || drag.depth != slot.depth
                            {
                                drag.before = slot.before;
                                drag.line_x = slot.line_x;
                                drag.line_y = slot.line_y;
                                drag.depth = slot.depth;
                                shell.request_redraw();
                            }
                        }
                        let max_scroll = self.view.0.borrow().max_scroll();
                        let cur_scroll = self.view.scroll();
                        if lp.y < AUTO_SCROLL_EDGE && cur_scroll > 0.0 {
                            publish(shell, Action::Scroll(-AUTO_SCROLL_STEP));
                            shell.request_redraw();
                        } else if lp.y > bounds.height - AUTO_SCROLL_EDGE && cur_scroll < max_scroll
                        {
                            publish(shell, Action::Scroll(AUTO_SCROLL_STEP));
                            shell.request_redraw();
                        }
                    }
                }
                let epoch = self.view.0.borrow().epoch;
                if state.blink_start.is_none() || epoch != state.seen_epoch {
                    state.blink_start = Some(*now);
                    state.seen_epoch = epoch;
                }
                if self.view.caret().is_some() {
                    let start = state.blink_start.unwrap_or(*now);
                    let phases =
                        now.saturating_duration_since(start).as_millis() / BLINK.as_millis();
                    state.blink_on = phases.is_multiple_of(2);
                    let next = start + BLINK * (phases as u32 + 1);
                    shell.request_redraw_at(next);
                    if let Some(caret) = self.view.caret_rect() {
                        use iced::advanced::input_method::{InputMethod, Purpose};
                        shell.request_input_method(&InputMethod::Enabled {
                            cursor: Rectangle::new(
                                Point::new(bounds.x + caret.x, bounds.y + caret.y),
                                caret.size(),
                            ),
                            purpose: Purpose::Normal,
                            preedit: state.preedit.as_ref().map(|p| p.as_ref()),
                        });
                    }
                } else {
                    state.blink_on = true;
                }
            }
            _ => {}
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
        use iced::advanced::Renderer as _;
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        let inner = self.view.0.borrow();
        let st = inner.style;
        let origin = Vector::new(bounds.x, bounds.y - inner.scroll);
        let quad = |renderer: &mut iced::Renderer, r: Rectangle, radius: f32, color: Color| {
            if let Some(b) = r.intersection(&clip) {
                let _ = b;
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: r,
                        border: iced::Border {
                            radius: radius.into(),
                            ..iced::Border::default()
                        },
                        ..renderer::Quad::default()
                    },
                    color,
                );
            }
        };
        let view = inner.scroll..inner.scroll + bounds.height;
        let first = inner
            .rows
            .partition_point(|r| r.top + r.height < view.start);
        let selection = inner.selection().or_else(|| {
            let (start, end) = self.pinned_selection?;
            let a = inner.find(start.key).map(|row| Pos {
                row,
                byte: inner.clamp_byte(row, start.byte),
            })?;
            let b = inner.find(end.key).map(|row| Pos {
                row,
                byte: inner.clamp_byte(row, end.byte),
            })?;
            Some(if a <= b { (a, b) } else { (b, a) })
        });
        let mut embeds_tinted = Vec::new();
        renderer.with_layer(clip, |renderer| {
            for (rect, icon) in inner.callout_boxes(first, &view) {
                let accent = crate::render::callout_accent(icon, &st.pal);
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: rect + origin,
                        border: crate::render::callout_border(accent),
                        ..renderer::Quad::default()
                    },
                    crate::render::callout_fill(accent),
                );
            }
            for i in first..inner.rows.len() {
                let row = &inner.rows[i];
                if row.top - row.gap > view.end {
                    break;
                }
                let x = inner.row_x(i);
                let at = Point::new(x, row.top) + origin;
                // Quote rules: one per quote level, beside the row.
                let mut level_x = inner.column_x;
                for (depth, level) in row.spec.levels.iter().enumerate() {
                    if *level == Level::Quote {
                        let shared_prev =
                            i > 0 && depth < row.spec.shared_levels(&inner.rows[i - 1].spec);
                        // The padding of this quote, of those inside it, and
                        // of a code box.
                        let ends = text_layout::quote_ends(&row.spec, depth);
                        let up = if shared_prev { row.gap } else { ends };
                        let shared_next = (inner.rows.get(i + 1))
                            .is_some_and(|n| depth < n.spec.shared_levels(&row.spec));
                        let down = if shared_next { 0.0 } else { ends };
                        // One pill over all the quote's rows.
                        let round = text_layout::QUOTE_RULE / 2.0;
                        let top = if shared_prev { 0.0 } else { round };
                        let bottom = if shared_next { 0.0 } else { round };
                        renderer.fill_quad(
                            renderer::Quad {
                                bounds: Rectangle::new(
                                    Point::new(level_x, row.top - up) + origin,
                                    Size::new(text_layout::QUOTE_RULE, row.height + up + down),
                                ),
                                border: iced::Border {
                                    radius: iced::border::top(top).bottom(bottom),
                                    ..iced::Border::default()
                                },
                                ..renderer::Quad::default()
                            },
                            st.accent,
                        );
                        level_x += text_layout::QUOTE_INDENT;
                    } else {
                        level_x += inner.level_indent(i, depth);
                    }
                }
                let RowContent::Text { .. } = &row.spec.content else {
                    if inner.embed_selected(i) {
                        embeds_tinted.push(Rectangle::new(
                            at,
                            Size::new(inner.row_width(i), row.height),
                        ));
                    }
                    continue;
                };
                if let Some(b) = inner.code_box(i) {
                    let selected = inner.is_block_selected(i);
                    let rect = b + Vector::new(origin.x, origin.y);
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds: rect,
                            border: iced::Border {
                                color: if selected { st.accent } else { st.code_border },
                                width: if selected { 2.0 } else { 1.0 },
                                radius: crate::theme::radius::MD.into(),
                            },
                            ..renderer::Quad::default()
                        },
                        st.code_bg,
                    );
                    if selected {
                        embeds_tinted.push(rect);
                    }
                    if inner.code_collapsible {
                        if let Some(h) = inner.code_header_rect(i) {
                            let header_rect = h + Vector::new(bounds.x, bounds.y);
                            let expanded = !inner.is_code_collapsed(i);
                            let copied = inner.copied_code == Some(row.spec.key);
                            let lang = inner.code_langs.get(&row.spec.key).map(|s| s.as_str());
                            draw_code_header(
                                renderer,
                                header_rect,
                                row.spec.key,
                                row.spec.text_str(),
                                lang,
                                expanded,
                                copied,
                                state.hover_code,
                                &st,
                                clip,
                            );
                        }
                    }
                }
                let Some(shaped) = row.shaped.as_ref() else {
                    continue;
                };
                // A table wider than the column shows only inside its frame.
                let wide = inner
                    .wide_table_rect(i)
                    .map(|r| r + Vector::new(bounds.x, bounds.y));
                let clip = match wide {
                    Some(frame) => match frame.intersection(&clip) {
                        Some(shown) => shown,
                        None => continue,
                    },
                    None => clip,
                };
                if wide.is_some() {
                    renderer.start_layer(clip);
                }
                if let Some(grid) = &shaped.grid {
                    draw_table_back(renderer, grid, at, &st);
                }
                if let Some(icon) = row.spec.title_icon() {
                    let size = st.typ.body_size;
                    draw_icon(
                        renderer,
                        icon,
                        size,
                        Point::new(
                            at.x - size - text_layout::CALLOUT_ICON_GAP,
                            at.y + shaped.line_height / 2.0,
                        ),
                        crate::render::callout_accent(icon, &st.pal),
                        clip,
                    );
                }
                if let Some((depth, marker)) = row.spec.marker_at() {
                    let column = inner.marker_column(i, depth);
                    draw_marker(
                        renderer,
                        marker,
                        Rectangle::new(
                            Point::new(at.x + column.start, at.y),
                            Size::new(column.end - column.start, shaped.line_height),
                        ),
                        &st,
                        clip,
                        state.hover_task == Some(row.spec.key),
                    );
                }
                // Marked text, new words, search highlights, chips, then the
                // selection.
                for d in &shaped.decos {
                    if let Deco::Mark(r) = d {
                        let radius = crate::theme::radius::MARK;
                        quad(renderer, *r + Vector::new(at.x, at.y), radius, st.mark);
                    }
                }
                for range in inner.changes.words(row.spec.key) {
                    for r in run_rects(shaped, range.start, range.end) {
                        quad(
                            renderer,
                            r + Vector::new(at.x, at.y),
                            crate::theme::radius::MARK,
                            st.added_tint,
                        );
                    }
                }
                for (range, current) in inner.highlights(row.spec.key) {
                    let color = if *current {
                        st.match_current_bg
                    } else {
                        st.match_bg
                    };
                    for r in run_rects(shaped, range.start, range.end) {
                        quad(renderer, r + Vector::new(at.x, at.y), 0.0, color);
                    }
                }
                for d in &shaped.decos {
                    if let Deco::Chip(r) = d {
                        let radius = crate::theme::radius::XS;
                        quad(renderer, *r + Vector::new(at.x, at.y), radius, st.chip);
                    }
                }
                if let Some((a, b)) = selection.filter(|(a, b)| a.row <= i && i <= b.row) {
                    let from = if i == a.row { a.byte } else { 0 };
                    let to = if i == b.row {
                        b.byte
                    } else {
                        row.spec.text_str().len()
                    };
                    let rects = run_rects(shaped, from, to);
                    let empty = rects.is_empty();
                    for r in rects {
                        quad(renderer, r + Vector::new(at.x, at.y), 0.0, st.selection);
                    }
                    // An empty row inside the selection still shows a sliver.
                    if empty && i < b.row {
                        quad(
                            renderer,
                            Rectangle::new(at, Size::new(4.0, shaped.line_height)),
                            0.0,
                            st.selection,
                        );
                    }
                }
                // An empty title shows the name of the callout's kind.
                let title = row.spec.title.as_deref().filter(|_| {
                    let composing = inner.caret.is_some_and(|c| c.row == i);
                    row.spec.text_str().is_empty() && !(composing && state.preedit.is_some())
                });
                if title.is_some()
                    || self.view.editing()
                        && state.preedit.is_none()
                        && inner.caret == Some(Pos { row: i, byte: 0 })
                        && row.spec.text_str().is_empty()
                        && row.spec.table_cols().is_none()
                {
                    if let Some(hint) = title.or_else(|| empty_row_placeholder(&row.spec)) {
                        use iced::advanced::text::{
                            Alignment, LineHeight, Shaping, Text, Wrapping,
                        };
                        let role = row.spec.role().unwrap_or(super::rows::TextRole::Paragraph);
                        let m = text_layout::metrics(role, "", &st.typ);
                        let font = if role == super::rows::TextRole::Code {
                            crate::fonts::MONO
                        } else {
                            iced::Font {
                                weight: match title {
                                    Some(_) => iced::font::Weight::Bold,
                                    None => iced::font::Weight::Normal,
                                },
                                ..iced::Font::with_name("Inter")
                            }
                        };
                        let color = match row.spec.title_icon() {
                            Some(icon) => crate::render::callout_accent(icon, &st.pal),
                            None => Color {
                                a: 0.45,
                                ..st.muted
                            },
                        };
                        renderer.fill_text(
                            Text {
                                content: hint.to_string(),
                                bounds: Size::new(inner.row_width(i), shaped.line_height),
                                size: iced::Pixels(m.font_size),
                                line_height: LineHeight::Absolute(iced::Pixels(shaped.line_height)),
                                font,
                                align_x: Alignment::Default,
                                align_y: iced::alignment::Vertical::Top,
                                shaping: Shaping::Auto,
                                wrapping: Wrapping::None,
                            },
                            Point::new(at.x + if title.is_some() { 0.0 } else { 2.0 }, at.y),
                            color,
                            clip,
                        );
                    }
                }
                renderer.fill_raw(Raw {
                    buffer: std::sync::Arc::downgrade(&shaped.buffer),
                    position: at,
                    color: st.fg,
                    clip_bounds: clip,
                });
                for cell in &shaped.cells {
                    renderer.fill_raw(Raw {
                        buffer: std::sync::Arc::downgrade(&cell.shaped.buffer),
                        position: at + Vector::new(cell.origin.x, cell.origin.y),
                        color: st.fg,
                        clip_bounds: clip,
                    });
                }
                if let Some(grid) = &shaped.grid {
                    draw_table_front(renderer, grid, at, &st);
                    if self.view.editing() {
                        if inner.is_block_selected(i) {
                            if let Some(tbl_r) = inner.table_bounds_rect(i) {
                                let win_tbl = tbl_r + Vector::new(bounds.x, bounds.y);
                                renderer.fill_quad(
                                    renderer::Quad {
                                        bounds: win_tbl,
                                        border: iced::Border {
                                            color: st.accent,
                                            width: 2.0,
                                            radius: crate::theme::radius::MD.into(),
                                        },
                                        snap: true,
                                        ..renderer::Quad::default()
                                    },
                                    st.embed_tint,
                                );
                            }
                        } else if let Some(cell_r) = inner.active_table_cell_rect(i) {
                            let win_cell = cell_r + Vector::new(bounds.x, bounds.y);
                            renderer.fill_quad(
                                renderer::Quad {
                                    bounds: win_cell,
                                    border: iced::Border {
                                        color: Color {
                                            a: 0.65,
                                            ..st.accent
                                        },
                                        width: 1.5,
                                        radius: 2.0.into(),
                                    },
                                    snap: true,
                                    ..renderer::Quad::default()
                                },
                                Color {
                                    a: 0.07,
                                    ..st.accent
                                },
                            );
                        }
                    }
                }
                for d in &shaped.decos {
                    let (Deco::Underline(r) | Deco::Strike(r)) = d else {
                        continue;
                    };
                    let color = if matches!(d, Deco::Underline(_)) {
                        st.accent
                    } else {
                        st.fg
                    };
                    quad(renderer, *r + Vector::new(at.x, at.y), 0.0, color);
                }
                if let Some(frame) = wide {
                    renderer.end_layer();
                    // Above the cells: a shade where the table goes on, and
                    // its scroll bar.
                    renderer.with_layer(clip, |renderer| {
                        let (x, max) = (row.hscroll, inner.max_hscroll(i));
                        crate::render::draw_overflow_shade(
                            renderer,
                            frame,
                            (x > 0.5, x < max - 0.5),
                            crate::theme::shadow::OVERFLOW_EDGE,
                        );
                        let key = row.spec.key;
                        let bar = self.bar_recent.is_none_or(|_| {
                            state.hover_row == Some(key)
                                || state.table_grab.is_some_and(|(k, _)| k == key)
                        });
                        if let Some(t) = inner.table_thumb(i).filter(|_| bar) {
                            let t = t + Vector::new(bounds.x, bounds.y);
                            quad(renderer, t, super::view::TABLE_BAR_W / 2.0, st.scrollbar);
                        }
                    });
                }
                if inner.is_heading_row(i) {
                    let key = row.spec.key;
                    let is_folded = inner.folded_rows.contains(&key);
                    let show_chev = is_folded
                        || state.hover_chevron == Some(key)
                        || state.hover_row == Some(key);
                    if show_chev {
                        if let Some(chev) = inner.chevron_rect(i) {
                            use iced::advanced::text::{
                                Alignment, LineHeight, Shaping, Text, Wrapping,
                            };
                            let icon_char = if is_folded {
                                crate::icon::ic::CHEVRON_RIGHT
                            } else {
                                crate::icon::ic::CHEVRON_DOWN
                            };
                            renderer.fill_text(
                                Text {
                                    content: icon_char.to_string(),
                                    bounds: Size::INFINITE,
                                    size: iced::Pixels(14.0),
                                    line_height: LineHeight::default(),
                                    font: crate::icon::font(),
                                    align_x: Alignment::Center,
                                    align_y: iced::alignment::Vertical::Center,
                                    shaping: Shaping::Advanced,
                                    wrapping: Wrapping::None,
                                },
                                Point::new(bounds.x + chev.center_x(), bounds.y + chev.center_y()),
                                st.muted,
                                clip,
                            );
                        }
                    }
                }
            }
        });
        drop(inner);
        for ((child, state), child_layout) in self
            .children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
        {
            if child_layout.bounds().intersects(&clip) {
                renderer.with_layer(clip, |renderer| {
                    child.as_widget().draw(
                        state,
                        renderer,
                        theme,
                        style,
                        child_layout,
                        cursor,
                        &clip,
                    );
                });
            }
        }
        renderer.with_layer(clip, |renderer| {
            for r in embeds_tinted {
                quad(renderer, r, crate::theme::radius::MD, st.embed_tint);
            }
            // While composing, the input method's preedit layer draws its
            // own caret.
            if self.view.caret().is_some() && state.preedit.is_none() && state.blink_on {
                let shown = |c: &Rectangle| {
                    // Not in a cell scrolled out of a wide table.
                    let inner = self.view.0.borrow();
                    inner
                        .caret
                        .and_then(|p| inner.wide_table_rect(p.row))
                        .is_none_or(|r| c.x >= r.x && c.x <= r.x + r.width)
                };
                if let Some(c) = self.view.caret_rect().filter(shown) {
                    quad(
                        renderer,
                        Rectangle::new(Point::new(bounds.x + c.x, bounds.y + c.y), c.size()),
                        0.0,
                        st.fg,
                    );
                }
            }
            if self.view.editing() {
                let inner = self.view.0.borrow();
                let handle_key = state
                    .handle_drag
                    .as_ref()
                    .map(|d| d.source)
                    .or(state.hover_handle)
                    .or(state.hover_row);
                if let Some(key) = handle_key {
                    if let Some(hr) = inner.find(key).and_then(|i| inner.handle_rect(i)) {
                        let win_hr =
                            Rectangle::new(Point::new(bounds.x + hr.x, bounds.y + hr.y), hr.size());
                        if state.hover_handle == Some(key) || state.handle_drag.is_some() {
                            quad(renderer, win_hr, 4.0, st.embed_tint);
                        }
                        let dot_color =
                            if state.hover_handle == Some(key) || state.handle_drag.is_some() {
                                st.fg
                            } else {
                                st.muted
                            };
                        let dx0 = win_hr.x + (win_hr.width - 7.0) * 0.5;
                        let dy0 = win_hr.y + (win_hr.height - 10.0) * 0.5;
                        for r in 0..3 {
                            for c in 0..2 {
                                quad(
                                    renderer,
                                    Rectangle::new(
                                        Point::new(dx0 + c as f32 * 5.0, dy0 + r as f32 * 4.0),
                                        Size::new(2.0, 2.0),
                                    ),
                                    1.0,
                                    dot_color,
                                );
                            }
                        }
                    }
                }
                // A table's add-column bar (right) and add-row bar (bottom):
                // shown while editing when the pointer is over the table/bars
                // or the caret is inside the table.
                use iced::advanced::Renderer as _;
                let caret_row = self.view.caret().map(|c| c.key);
                let mut shown = vec![state.hover_row, caret_row];
                if shown[0] == shown[1] {
                    shown.pop();
                }
                for key in shown.into_iter().flatten() {
                    let Some(i) = inner.find(key) else {
                        continue;
                    };
                    for (rect, hot) in [
                        (inner.table_add_rect(i), state.hover_add == Some(key)),
                        (
                            inner.table_add_row_rect(i),
                            state.hover_add_row == Some(key),
                        ),
                    ] {
                        let Some(r) = rect else {
                            continue;
                        };
                        let win = r + Vector::new(bounds.x, bounds.y);
                        renderer.fill_quad(
                            renderer::Quad {
                                bounds: win,
                                border: iced::Border {
                                    color: if hot { st.accent } else { st.table_border },
                                    width: 1.0,
                                    radius: 5.0.into(),
                                },
                                snap: true,
                                ..renderer::Quad::default()
                            },
                            if hot {
                                st.embed_tint
                            } else {
                                Color::TRANSPARENT
                            },
                        );
                        use iced::advanced::text::{
                            Alignment, LineHeight, Shaping, Text, Wrapping,
                        };
                        renderer.fill_text(
                            Text {
                                content: "+".to_string(),
                                bounds: Size::INFINITE,
                                size: iced::Pixels(13.0),
                                line_height: LineHeight::default(),
                                font: iced::Font::default(),
                                align_x: Alignment::Center,
                                align_y: iced::alignment::Vertical::Center,
                                shaping: Shaping::Basic,
                                wrapping: Wrapping::None,
                            },
                            Point::new(win.center_x(), win.center_y()),
                            if hot { st.fg } else { st.muted },
                            clip,
                        );
                    }
                }
                // The grips of the hovered cell's row and column; over a
                // grip, its row or column tinted.
                if let Some((key, grip)) = state.hover_grip {
                    if let Some(tint_r) = inner
                        .find(key)
                        .and_then(|i| inner.table_grip_tint_rect(i, grip))
                    {
                        let win_tint = tint_r + Vector::new(bounds.x, bounds.y);
                        quad(
                            renderer,
                            win_tint,
                            2.0,
                            Color {
                                a: 0.12,
                                ..st.accent
                            },
                        );
                    }
                }
                if let Some((key, row, col)) = state.hover_cell {
                    if let Some(i) = inner.find(key) {
                        for grip in [TableGrip::Row(row), TableGrip::Col(col)] {
                            let Some(r) = inner.table_grip_rect(i, grip) else {
                                continue;
                            };
                            let win = r + Vector::new(bounds.x, bounds.y);
                            let hot = state.hover_grip == Some((key, grip));
                            quad(
                                renderer,
                                win,
                                4.0,
                                if hot { st.accent } else { st.table_border },
                            );
                            let dot = if hot { st.accent_fg } else { st.fg };
                            let (n, step, vertical) = match grip {
                                TableGrip::Row(_) => (3, 4.0, true),
                                TableGrip::Col(_) => (3, 5.0, false),
                            };
                            for k in 0..n {
                                let d = (k as f32 - 1.0) * step;
                                let c = if vertical {
                                    Point::new(win.center_x(), win.center_y() + d)
                                } else {
                                    Point::new(win.center_x() + d, win.center_y())
                                };
                                quad(
                                    renderer,
                                    Rectangle::new(c - Vector::new(1.0, 1.0), Size::new(2.0, 2.0)),
                                    1.0,
                                    dot,
                                );
                            }
                        }
                    }
                }
                if let Some(drag) = state.row_drag.as_ref().filter(|d| d.moved) {
                    if let Some(i) = inner.find(drag.key) {
                        if let Some(src_r) =
                            inner.table_grip_tint_rect(i, TableGrip::Row(drag.from))
                        {
                            quad(
                                renderer,
                                src_r + Vector::new(bounds.x, bounds.y),
                                2.0,
                                Color {
                                    a: 0.16,
                                    ..st.accent
                                },
                            );
                        }
                        if let (Some((_, y)), Some(r)) = (drag.slot, inner.table_add_rect(i)) {
                            let x = inner.frame_x(i);
                            let w = (r.x - super::view::TABLE_ADD_GAP - x).max(0.0);
                            quad(
                                renderer,
                                Rectangle::new(
                                    Point::new(bounds.x + x, bounds.y + y - 1.0),
                                    Size::new(w, 2.0),
                                ),
                                1.0,
                                st.accent,
                            );
                            quad(
                                renderer,
                                Rectangle::new(
                                    Point::new(bounds.x + x - 3.0, bounds.y + y - 3.0),
                                    Size::new(6.0, 6.0),
                                ),
                                3.0,
                                st.accent,
                            );
                        }
                    }
                }
                if let Some(drag) = state.col_drag.as_ref().filter(|d| d.moved) {
                    if let Some(i) = inner.find(drag.key) {
                        if let Some(src_r) =
                            inner.table_grip_tint_rect(i, TableGrip::Col(drag.from))
                        {
                            quad(
                                renderer,
                                src_r + Vector::new(bounds.x, bounds.y),
                                2.0,
                                Color {
                                    a: 0.16,
                                    ..st.accent
                                },
                            );
                        }
                        if let (Some((_, x)), Some(r)) = (drag.slot, inner.table_add_rect(i)) {
                            quad(
                                renderer,
                                Rectangle::new(
                                    Point::new(bounds.x + x - 1.0, bounds.y + r.y),
                                    Size::new(2.0, r.height.max(0.0)),
                                ),
                                1.0,
                                st.accent,
                            );
                            quad(
                                renderer,
                                Rectangle::new(
                                    Point::new(bounds.x + x - 3.0, bounds.y + r.y - 3.0),
                                    Size::new(6.0, 6.0),
                                ),
                                3.0,
                                st.accent,
                            );
                        }
                    }
                }
                if let Some(drag) = state.handle_drag.as_ref().filter(|d| d.moved) {
                    let right = inner.column_x + inner.column_w;
                    let line = Rectangle::new(
                        Point::new(bounds.x + drag.line_x, bounds.y + drag.line_y - 1.0),
                        Size::new((right - drag.line_x).max(0.0), 2.0),
                    );
                    quad(renderer, line, 1.0, st.accent);
                }
            }
            let inner = self.view.0.borrow();
            for drawn in inner.drawn_changes() {
                let hot = state.hover_change == Some(drawn.change)
                    || inner.changes.current() == Some(drawn.change);
                let color = if drawn.removed { st.removed } else { st.added };
                let r = inner.change_rect(&drawn, hot) + Vector::new(bounds.x, bounds.y);
                quad(
                    renderer,
                    r,
                    r.width.min(r.height) / 2.0,
                    Color {
                        a: if drawn.read && !hot { 0.45 } else { 1.0 },
                        ..color
                    },
                );
            }
            drop(inner);
            let bar_shown = self
                .bar_recent
                .is_none_or(|recent| recent || state.bar_hover || state.bar_grab.is_some());
            if bar_shown {
                if let Some(t) = thumb(self.view, bounds) {
                    quad(renderer, t, SCROLLBAR_W / 2.0, st.scrollbar);
                }
            }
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
        let state = tree.state.downcast_ref::<State>();
        if state.handle_drag.as_ref().is_some_and(|d| d.moved)
            || state.row_drag.as_ref().is_some_and(|d| d.moved)
            || state.col_drag.as_ref().is_some_and(|d| d.moved)
        {
            return mouse::Interaction::Grabbing;
        }
        let bounds = layout.bounds();
        let Some(p) = cursor.position_over(bounds) else {
            return mouse::Interaction::default();
        };
        if p.x >= bounds.x + bounds.width - SCROLLBAR_HIT {
            return mouse::Interaction::default();
        }
        let local_p = Point::new(p.x - bounds.x, p.y - bounds.y);
        if self.view.0.borrow().code_header_hit(local_p).is_some() {
            return mouse::Interaction::Pointer;
        }
        if state.table_grab.is_some() || self.view.0.borrow().table_bar_at(local_p).is_some() {
            return mouse::Interaction::default();
        }
        if state.hover_chevron.is_some()
            || state.hover_change.is_some()
            || state.hover_task.is_some()
            || (state.hover_link.is_some() && (!self.view.editing() || state.modifiers.command()))
            || (self.view.editing() && (state.hover_add.is_some() || state.hover_add_row.is_some()))
        {
            return mouse::Interaction::Pointer;
        }
        if self.view.editing() && (state.hover_handle.is_some() || state.hover_grip.is_some()) {
            return mouse::Interaction::Grab;
        }
        for ((child, state), child_layout) in self
            .children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
        {
            if child_layout.bounds().contains(p) {
                return child.as_widget().mouse_interaction(
                    state,
                    child_layout,
                    cursor,
                    viewport,
                    renderer,
                );
            }
        }
        mouse::Interaction::Text
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        overlay::from_children(
            &mut self.children,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<Message> Surface<'_, Message> {
    /// The scroll offset for a thumb whose top is at widget y `top`.
    fn bar_scroll(&self, bounds: Rectangle, top: f32, len: f32) -> f32 {
        let inner = self.view.0.borrow();
        let track = (bounds.height - len).max(1.0);
        ((top - bounds.y) / track).clamp(0.0, 1.0) * inner.max_scroll()
    }
}

/// Rectangles covering bytes `from..to` of a shaped row, one per line.
pub(crate) fn run_rects(shaped: &text_layout::Shaped, from: usize, to: usize) -> Vec<Rectangle> {
    use iced::advanced::graphics::text::cosmic_text::{Affinity, Cursor};
    let mut out = Vec::new();
    if from >= to {
        return out;
    }
    // A table: each cell's part of the range, where the cell sits.
    if !shaped.cells.is_empty() {
        for cell in &shaped.cells {
            let (a, b) = (from.max(cell.start), to.min(cell.start + cell.len));
            if a < b {
                let off = Vector::new(cell.origin.x, cell.origin.y);
                out.extend(
                    run_rects(&cell.shaped, a - cell.start, b - cell.start)
                        .into_iter()
                        .map(|r| r + off),
                );
            }
        }
        return out;
    }
    // A code gap at either end stays out of the range: from the gap's
    // right edge, to its left edge.
    let at = |byte: usize, right: bool| {
        let inside = shaped.pad_at(byte).is_some_and(|p| p.lead == right);
        let c = shaped.cursor_side(byte, Affinity::default(), inside);
        Cursor::new(c.line, c.index)
    };
    let (a, b) = (at(from, true), at(to, false));
    for run in shaped.buffer.layout_runs() {
        if let Some((x, w)) = run.highlight(a, b) {
            if w > 0.0 {
                out.push(Rectangle::new(
                    Point::new(x, run.line_top),
                    Size::new(w, run.line_height),
                ));
            }
        }
    }
    out
}

/// A table row's frame fills, as the reader's `AdaptiveTable` draws them:
/// the body, then the header.
fn draw_table_back(
    renderer: &mut iced::Renderer,
    grid: &text_layout::TableGrid,
    at: Point,
    st: &text_layout::SurfaceStyle,
) {
    use iced::advanced::Renderer as _;
    let size = table_size(grid);
    let radius = crate::theme::radius::TABLE;
    renderer.fill_quad(
        renderer::Quad {
            bounds: Rectangle::new(at, size),
            border: iced::Border {
                radius: radius.into(),
                ..Default::default()
            },
            snap: true,
            ..renderer::Quad::default()
        },
        st.table_bg,
    );
    if let Some(&h) = grid.rows.first() {
        let bottom = if grid.rows.len() <= 1 { radius } else { 0.0 };
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle::new(at, Size::new(size.width, h)),
                border: iced::Border {
                    radius: iced::border::Radius {
                        top_left: radius,
                        top_right: radius,
                        bottom_right: bottom,
                        bottom_left: bottom,
                    },
                    ..Default::default()
                },
                snap: true,
                ..renderer::Quad::default()
            },
            st.table_header_bg,
        );
    }
}

/// A table row's rules between rows, then its frame stroke.
fn draw_table_front(
    renderer: &mut iced::Renderer,
    grid: &text_layout::TableGrid,
    at: Point,
    st: &text_layout::SurfaceStyle,
) {
    use iced::advanced::Renderer as _;
    let size = table_size(grid);
    let mut y = at.y;
    for h in grid.rows.iter().take(grid.rows.len().saturating_sub(1)) {
        y += h;
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle::new(
                    Point::new(at.x + 1.0, y),
                    Size::new((size.width - 2.0).max(0.0), text_layout::TABLE_RULE),
                ),
                snap: true,
                ..renderer::Quad::default()
            },
            st.table_border,
        );
        y += text_layout::TABLE_RULE;
    }
    renderer.fill_quad(
        renderer::Quad {
            bounds: Rectangle::new(at, size),
            border: iced::Border {
                color: st.table_border,
                width: 1.0,
                radius: crate::theme::radius::TABLE.into(),
            },
            snap: true,
            ..renderer::Quad::default()
        },
        iced::Color::TRANSPARENT,
    );
}

fn table_size(grid: &text_layout::TableGrid) -> Size {
    let rules = grid.rows.len().saturating_sub(1) as f32 * text_layout::TABLE_RULE;
    Size::new(
        grid.cols.iter().sum(),
        grid.rows.iter().sum::<f32>() + rules,
    )
}

/// Draws `icon` with its left edge and its middle at `at`.
fn draw_icon(
    renderer: &mut iced::Renderer,
    icon: char,
    size: f32,
    at: Point,
    color: Color,
    clip: Rectangle,
) {
    use iced::advanced::text::{Alignment, LineHeight, Shaping, Text, Wrapping};
    renderer.fill_text(
        Text {
            content: icon.to_string(),
            bounds: Size::new(size * 1.5, size * 1.5),
            size: iced::Pixels(size),
            line_height: LineHeight::Absolute(iced::Pixels(size)),
            font: crate::icon::font(),
            align_x: Alignment::Default,
            align_y: iced::alignment::Vertical::Center,
            shaping: Shaping::Basic,
            wrapping: Wrapping::None,
        },
        at,
        color,
        clip,
    );
}

fn draw_code_header(
    renderer: &mut iced::Renderer,
    header: Rectangle,
    key: RowKey,
    text: &str,
    lang: Option<&str>,
    expanded: bool,
    copied: bool,
    hover_hit: Option<CodeHit>,
    st: &text_layout::SurfaceStyle,
    clip: Rectangle,
) {
    use iced::advanced::text::{Alignment, LineHeight, Shaping, Text, Wrapping};
    use iced::advanced::Renderer as _;

    let header_clip = header.intersection(&clip).unwrap_or(header);

    // 1. Draw subtle header background bar
    renderer.fill_quad(
        renderer::Quad {
            bounds: header,
            border: iced::Border {
                radius: iced::border::Radius {
                    top_left: crate::theme::radius::MD,
                    top_right: crate::theme::radius::MD,
                    bottom_left: if expanded {
                        0.0
                    } else {
                        crate::theme::radius::MD
                    },
                    bottom_right: if expanded {
                        0.0
                    } else {
                        crate::theme::radius::MD
                    },
                },
                ..Default::default()
            },
            snap: true,
            ..renderer::Quad::default()
        },
        st.code_bg,
    );

    // 2. Left side: "</>" badge in monospace + Language + Line count
    renderer.fill_text(
        Text {
            content: "</>".to_string(),
            bounds: Size::new(26.0, header.height),
            size: iced::Pixels(12.0),
            line_height: LineHeight::Absolute(iced::Pixels(header.height)),
            font: crate::fonts::MONO,
            align_x: Alignment::Default,
            align_y: iced::alignment::Vertical::Top,
            shaping: Shaping::Basic,
            wrapping: Wrapping::None,
        },
        Point::new(header.x + 14.0, header.y),
        st.muted,
        header_clip,
    );

    let lang_name = crate::render::code_lang_label(lang);
    let lines = crate::render::code_line_count(text);
    let label = format!(
        "{lang_name}   ·   {lines} line{}",
        if lines == 1 { "" } else { "s" }
    );

    let mut font = iced::Font::with_name("Inter");
    font.weight = iced::font::Weight::Semibold;
    renderer.fill_text(
        Text {
            content: label,
            bounds: Size::new((header.width - 130.0).max(40.0), header.height),
            size: iced::Pixels(12.5),
            line_height: LineHeight::Absolute(iced::Pixels(header.height)),
            font,
            align_x: Alignment::Default,
            align_y: iced::alignment::Vertical::Top,
            shaping: Shaping::Auto,
            wrapping: Wrapping::None,
        },
        Point::new(header.x + 44.0, header.y),
        st.fg,
        header_clip,
    );

    // 3. Copy button (with outlined pill and hover fill)
    let copy_r = super::view::Inner::code_copy_rect(header);
    let copy_hover = matches!(hover_hit, Some(CodeHit::Copy(k)) if k == key);
    renderer.fill_quad(
        renderer::Quad {
            bounds: copy_r,
            border: iced::Border {
                color: if copied {
                    st.accent
                } else if copy_hover {
                    st.pal.border_strong()
                } else {
                    st.code_border
                },
                width: 1.0,
                radius: crate::theme::radius::SM.into(),
            },
            snap: true,
            ..renderer::Quad::default()
        },
        if copied {
            Color {
                a: 0.16,
                ..st.accent
            }
        } else if copy_hover {
            st.pal.hover()
        } else {
            st.code_bg
        },
    );
    let copy_icon = if copied {
        crate::icon::ic::CHECK
    } else {
        crate::icon::ic::COPY
    };
    let copy_color = if copied {
        st.accent
    } else if copy_hover {
        st.fg
    } else {
        st.muted
    };
    renderer.fill_text(
        Text {
            content: copy_icon.to_string(),
            bounds: Size::INFINITE,
            size: iced::Pixels(13.0),
            line_height: LineHeight::default(),
            font: crate::icon::font(),
            align_x: Alignment::Center,
            align_y: iced::alignment::Vertical::Center,
            shaping: Shaping::Advanced,
            wrapping: Wrapping::None,
        },
        Point::new(copy_r.center_x(), copy_r.center_y()),
        copy_color,
        header_clip,
    );

    // 4. Chevron button (with subtle hover fill)
    let chev_r = super::view::Inner::code_chevron_rect(header);
    let chev_hover = matches!(hover_hit, Some(CodeHit::Toggle(k)) if k == key);
    if chev_hover {
        renderer.fill_quad(
            renderer::Quad {
                bounds: chev_r,
                border: iced::Border {
                    radius: crate::theme::radius::SM.into(),
                    ..Default::default()
                },
                snap: true,
                ..renderer::Quad::default()
            },
            st.pal.hover(),
        );
    }
    let chev_icon = if expanded {
        crate::icon::ic::CHEVRON_UP
    } else {
        crate::icon::ic::CHEVRON_DOWN
    };
    renderer.fill_text(
        Text {
            content: chev_icon.to_string(),
            bounds: Size::INFINITE,
            size: iced::Pixels(14.0),
            line_height: LineHeight::default(),
            font: crate::icon::font(),
            align_x: Alignment::Center,
            align_y: iced::alignment::Vertical::Center,
            shaping: Shaping::Advanced,
            wrapping: Wrapping::None,
        },
        Point::new(chev_r.center_x(), chev_r.center_y()),
        if chev_hover { st.fg } else { st.muted },
        header_clip,
    );

    // 5. If expanded, divider rule under header
    if expanded {
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle::new(
                    Point::new(header.x, header.y + header.height),
                    Size::new(header.width, 1.0),
                ),
                snap: true,
                ..renderer::Quad::default()
            },
            st.code_border,
        );
    }
}

fn empty_row_placeholder(spec: &super::rows::RowSpec) -> Option<&'static str> {
    use super::rows::TextRole;
    match spec.role()? {
        TextRole::Heading(1) => Some("Heading 1"),
        TextRole::Heading(2) => Some("Heading 2"),
        TextRole::Heading(3) => Some("Heading 3"),
        TextRole::Heading(4) => Some("Heading 4"),
        TextRole::Heading(5) => Some("Heading 5"),
        TextRole::Heading(_) => Some("Heading 6"),
        TextRole::Code => Some("Write code…"),
        TextRole::Table { .. } => None,
        TextRole::Paragraph => {
            if matches!(spec.marker(), Some(Marker::Task(_))) {
                Some("To-do")
            } else if spec.marker().is_some() {
                Some("List item")
            } else if matches!(
                spec.levels.last(),
                Some(Level::Quote | Level::Callout { .. })
            ) {
                Some("Quote")
            } else if spec.levels.is_empty() {
                Some("Type '/' for commands…")
            } else {
                None
            }
        }
    }
}

/// Draws `marker` in `column`: the marker column beside the item's first
/// line.
fn draw_marker(
    renderer: &mut iced::Renderer,
    marker: Marker,
    column: Rectangle,
    st: &text_layout::SurfaceStyle,
    clip: Rectangle,
    hovered: bool,
) {
    use iced::advanced::text::{Alignment, LineHeight, Shaping, Text, Wrapping};
    use iced::advanced::Renderer as _;
    match marker {
        Marker::Task(checked) => {
            let b = text_layout::TASK_BOX;
            let r = Rectangle::new(
                Point::new(column.x, column.y + (column.height - b) / 2.0),
                Size::new(b, b),
            );
            renderer.fill_quad(
                renderer::Quad {
                    bounds: r,
                    border: iced::Border {
                        color: if checked || hovered {
                            st.accent
                        } else {
                            st.muted
                        },
                        width: 1.5,
                        radius: crate::theme::radius::XS.into(),
                    },
                    ..renderer::Quad::default()
                },
                if checked {
                    st.accent
                } else if hovered {
                    Color {
                        a: 0.14,
                        ..st.accent
                    }
                } else {
                    Color::TRANSPARENT
                },
            );
            if checked {
                renderer.fill_text(
                    Text {
                        content: crate::icon::ic::CHECK.to_string(),
                        bounds: Size::INFINITE,
                        size: iced::Pixels(11.0),
                        line_height: LineHeight::default(),
                        font: crate::icon::font(),
                        align_x: Alignment::Center,
                        // Its line is a little taller than the box, so the
                        // reader's layout puts it at the box's top.
                        align_y: iced::alignment::Vertical::Top,
                        shaping: Shaping::Advanced,
                        wrapping: Wrapping::None,
                    },
                    Point::new(r.center_x(), r.y),
                    st.accent_fg,
                    clip,
                );
            }
        }
        _ => {
            let label = text_layout::marker_label(marker).unwrap_or_default();
            let size = st.typ.body_size;
            renderer.fill_text(
                Text {
                    content: label,
                    bounds: column.size(),
                    size: iced::Pixels(size),
                    line_height: LineHeight::Relative(st.typ.line_height),
                    font: iced::Font::with_name("Inter"),
                    align_x: Alignment::Default,
                    align_y: iced::alignment::Vertical::Top,
                    shaping: Shaping::Auto,
                    wrapping: Wrapping::None,
                },
                column.position(),
                st.muted,
                clip,
            );
        }
    }
}

impl<'a, Message: 'a> From<Surface<'a, Message>> for Element<'a, Message> {
    fn from(s: Surface<'a, Message>) -> Self {
        Element::new(s)
    }
}
