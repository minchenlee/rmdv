//! Lays out only the rows of a very long block that are near the viewport.
//!
//! [`crate::virt`] windows a document by block, so a single block that is
//! itself thousands of rows long (a task list, a table, a code listing) would
//! still be built, wrapped, and walked in full on every frame. [`RowColumn`]
//! windows the rows inside one block the same way.
//!
//! The widget finds its window by itself. Every event, a redraw included,
//! tells it where the viewport is; when rows near the viewport are missing it
//! invalidates the layout, and iced lays it out again before the frame is
//! drawn. Rows outside the window stand in with an estimated height, or their
//! last laid-out one.
//!
//! A row laid out for the first time above the viewport can turn out taller
//! or shorter than its estimate, which would move the text being read. The
//! column then asks the reader to scroll by the difference
//! ([`Message::ReaderRowsShifted`]), handled before the frame is drawn too.

use crate::app::Message;
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell};
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector};
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

/// Rows this far beyond the viewport, in viewport heights, are laid out.
const OVERSCAN: f32 = 1.0;
/// The window moves once laid-out rows reach less than this far beyond it.
const SLACK: f32 = 0.35;
/// Height assumed for the viewport until the first event reports it.
const FIRST_VIEWPORT: f32 = 1200.0;

/// Handed to [`Operation::custom`] before the rows of a [`RowColumn`]. An
/// operation that needs rows outside the window sets `wanted`; those rows
/// are then built and laid out just for it.
#[derive(Default)]
pub struct RowsWanted {
    pub wanted: Option<Range<usize>>,
}

/// Handed to [`Operation::custom`] ahead of each row's own content, with the
/// row's bounds.
pub struct RowStart(pub usize);

/// Vertical extent of the viewport, in the column's own coordinates.
pub type Band = (f32, f32);

/// Row heights, laid out or estimated, and where each row starts.
#[derive(Default)]
struct Heights {
    height: Vec<f32>,
    /// `top[r]` = y of row `r`; one more entry for the end.
    top: Vec<f32>,
    spacing: f32,
}

impl Heights {
    fn resize(&mut self, count: usize, spacing: f32, estimate: impl Fn(usize) -> f32) {
        self.height.truncate(count);
        for row in self.height.len()..count {
            self.height.push(estimate(row));
        }
        self.spacing = spacing;
        self.rebuild_tops(0);
    }

    fn rebuild_tops(&mut self, from: usize) {
        self.top.resize(self.height.len() + 1, 0.0);
        if from == 0 {
            self.top[0] = 0.0;
        }
        for row in from..self.height.len() {
            self.top[row + 1] = self.top[row] + self.height[row] + self.spacing;
        }
    }

    /// The first row that ends below `y`, or the row count past the end.
    fn row_at(&self, y: f32) -> usize {
        self.top[1..].partition_point(|end| *end <= y)
    }

    /// Height of the whole column: no gap after the last row.
    fn total(&self) -> f32 {
        match self.top.last() {
            Some(end) if !self.height.is_empty() => end - self.spacing,
            _ => 0.0,
        }
    }

    /// Rows that touch `band`; empty when the column lies outside it.
    fn rows_in(&self, (lo, hi): Band) -> Range<usize> {
        if hi < 0.0 || lo > self.total() {
            return 0..0;
        }
        let count = self.height.len();
        let start = self.row_at(lo);
        let end = self.top[..count].partition_point(|top| *top < hi);
        start..end.max(start)
    }
}

type Built<'a> = Element<'a, Message>;

/// A column of `count` rows that builds and lays out only those near the
/// viewport. Rows fill the column's width.
pub struct RowColumn<'a> {
    count: usize,
    spacing: f32,
    /// What the heights depend on besides the width. A change of the rows'
    /// source alone keeps the heights, as estimates.
    source: (usize, usize),
    metrics: u64,
    estimate: Box<dyn Fn(usize, f32) -> f32 + 'a>,
    build: Box<dyn Fn(usize) -> Built<'a> + 'a>,
    /// Parallel to `State::mounted`.
    rows: RefCell<Vec<Built<'a>>>,
    /// Where the viewport is, when a wrapper has to say so.
    band: Option<Rc<Cell<Option<Band>>>>,
    /// Whether the column scrolls with the reader, which can make up for
    /// rows that change height above the viewport.
    in_reader: bool,
}

#[derive(Default)]
struct State {
    source: (usize, usize),
    metrics: u64,
    width: f32,
    heights: Heights,
    /// Rows with a widget tree, ascending; parallel to the tree's children
    /// and the layout's.
    mounted: Vec<usize>,
    band: Option<Band>,
    /// Mounted rows whose text holds a selection: they stay mounted, so ⌘C
    /// still copies it.
    selected: Vec<usize>,
    /// How far the first row in view moved, not yet reported.
    shift: f32,
}

impl<'a> RowColumn<'a> {
    /// `source` identifies the rows' content (its address and length);
    /// `metrics` hashes whatever else sets their heights, such as font sizes.
    /// `estimate` guesses a row's height at a width.
    pub fn new(
        count: usize,
        source: (usize, usize),
        metrics: u64,
        estimate: impl Fn(usize, f32) -> f32 + 'a,
        build: impl Fn(usize) -> Element<'a, Message> + 'a,
    ) -> Self {
        Self {
            count,
            spacing: 0.0,
            source,
            metrics,
            estimate: Box::new(estimate),
            build: Box::new(build),
            rows: RefCell::default(),
            band: None,
            in_reader: false,
        }
    }

    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }

    pub fn in_reader(mut self, in_reader: bool) -> Self {
        self.in_reader = in_reader;
        self
    }

    /// Reads the viewport from `band` instead of the events' own: a
    /// horizontal scrollable in between reports only its own bounds.
    pub fn band(mut self, band: Rc<Cell<Option<Band>>>) -> Self {
        self.band = Some(band);
        self
    }

    /// Mounts exactly `wanted` (ascending), keeping the rows already there.
    fn mount(&mut self, tree: &mut Tree, wanted: &[usize]) {
        let state = tree.state.downcast_mut::<State>();
        if state.mounted == wanted {
            return;
        }
        let old_rows = std::mem::take(&mut state.mounted);
        let old_built = std::mem::take(self.rows.get_mut());
        let old_trees = std::mem::take(&mut tree.children);
        let mut old = old_rows
            .into_iter()
            .zip(old_built.into_iter().zip(old_trees))
            .peekable();
        for &row in wanted {
            while old.next_if(|(r, _)| *r < row).is_some() {}
            let (built, child) = match old.next_if(|(r, _)| *r == row) {
                Some((_, kept)) => kept,
                None => {
                    let built = (self.build)(row);
                    let child = Tree::new(&built);
                    (built, child)
                }
            };
            self.rows.get_mut().push(built);
            tree.children.push(child);
        }
        tree.state.downcast_mut::<State>().mounted = wanted.to_vec();
    }
}

/// Finds whether a text widget holds a selection of its own.
struct HoldsSelection(bool);

impl Operation for HoldsSelection {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn custom(
        &mut self,
        _id: Option<&iced::widget::Id>,
        _bounds: Rectangle,
        state: &mut dyn std::any::Any,
    ) {
        if let Some(text) = state.downcast_ref::<iced_selection::text::RichState<Message>>() {
            self.0 |= text.has_selection() || text.dragging().is_some();
        }
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for RowColumn<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<State>();
        let keep = state.mounted.partition_point(|row| *row < self.count);
        state.mounted.truncate(keep);
        tree.children.truncate(keep);
        let mut rows = self.rows.borrow_mut();
        rows.clear();
        for (&row, child) in state.mounted.iter().zip(&mut tree.children) {
            let built = (self.build)(row);
            child.diff(built.as_widget());
            rows.push(built);
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let width = limits.max().width;
        let state = tree.state.downcast_mut::<State>();
        // Heights at another width or font size say nothing about these.
        let reflowed = state.width != width || state.metrics != self.metrics;
        let edited = state.source != self.source;
        if reflowed {
            state.heights.height.clear();
        }
        if reflowed || state.heights.height.len() != self.count {
            state
                .heights
                .resize(self.count, self.spacing, |row| (self.estimate)(row, width));
        }
        state.width = width;
        state.metrics = self.metrics;
        state.source = self.source;

        let band = state.band.unwrap_or((0.0, FIRST_VIEWPORT));
        // The row at the top of the viewport stays put when rows above it
        // get their real heights.
        let anchor = state.heights.row_at(band.0.max(0.0));
        let anchor_top = state.heights.top[anchor];
        // Once the whole column is above the viewport its height stays as it
        // is, so nothing below it moves.
        let margin = if anchor < self.count {
            (band.1 - band.0) * OVERSCAN
        } else {
            0.0
        };

        let limits = layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
        let mut nodes: Vec<(usize, layout::Node)> = Vec::new();
        // Real heights can be smaller than the estimates: look again until
        // the rows cover the band.
        for _ in 0..8 {
            let state = tree.state.downcast_mut::<State>();
            let shift = state.heights.top[anchor] - anchor_top;
            let window = state
                .heights
                .rows_in((band.0 + shift - margin, band.1 + shift + margin));
            let mut wanted: Vec<usize> = window.clone().collect();
            let held = |row: &usize| !window.contains(row) && state.mounted.contains(row);
            wanted.extend(state.selected.iter().copied().filter(held));
            wanted.sort_unstable();
            if nodes.iter().map(|(row, _)| row).eq(&wanted) {
                break;
            }
            self.mount(tree, &wanted);

            let state = tree.state.downcast_mut::<State>();
            let mut first_changed = None;
            let mut done = nodes.into_iter().peekable();
            nodes = Vec::with_capacity(wanted.len());
            for (k, &row) in wanted.iter().enumerate() {
                while done.next_if(|(r, _)| *r < row).is_some() {}
                if let Some(kept) = done.next_if(|(r, _)| *r == row) {
                    nodes.push(kept);
                    continue;
                }
                let node = self.rows.get_mut()[k].as_widget_mut().layout(
                    &mut tree.children[k],
                    renderer,
                    &limits,
                );
                let height = node.size().height;
                if state.heights.height[row] != height {
                    state.heights.height[row] = height;
                    first_changed.get_or_insert(row);
                }
                nodes.push((row, node));
            }
            if let Some(row) = first_changed {
                state.heights.rebuild_tops(row);
            }
        }

        let state = tree.state.downcast_mut::<State>();
        // At another width everything moved: there is no place to keep.
        if state.band.is_some() && !reflowed && !edited {
            state.shift += state.heights.top[anchor] - anchor_top;
        }
        let nodes = nodes
            .into_iter()
            .map(|(row, node)| node.move_to(Point::new(0.0, state.heights.top[row])))
            .collect();
        layout::Node::with_children(Size::new(width, state.heights.total()), nodes)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        let mut ask = RowsWanted::default();
        operation.custom(None, layout.bounds(), &mut ask);
        let state = tree.state.downcast_ref::<State>();
        let extra = ask.wanted.unwrap_or_default();
        let extra = extra.start..extra.end.min(self.count);
        let detached = |row: usize, operation: &mut dyn Operation| {
            let mut built = (self.build)(row);
            let mut child = Tree::new(&built);
            let limits = layout::Limits::new(Size::ZERO, Size::new(state.width, f32::INFINITY));
            let node = built.as_widget_mut().layout(&mut child, renderer, &limits);
            let at = layout.position() - Point::ORIGIN + Vector::new(0.0, state.heights.top[row]);
            operation.custom(
                None,
                Rectangle::new(Point::ORIGIN + at, node.size()),
                &mut RowStart(row),
            );
            built.as_widget_mut().operate(
                &mut child,
                Layout::with_offset(at, &node),
                renderer,
                operation,
            );
        };
        let mut pending = extra.peekable();
        for (((&row, built), child), node) in state
            .mounted
            .iter()
            .zip(self.rows.get_mut())
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            while let Some(missing) = pending.next_if(|r| *r < row) {
                detached(missing, operation);
            }
            let _ = pending.next_if_eq(&row);
            operation.custom(None, node.bounds(), &mut RowStart(row));
            built
                .as_widget_mut()
                .operate(child, node, renderer, operation);
        }
        for missing in pending {
            detached(missing, operation);
        }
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
        let state = tree.state.downcast_mut::<State>();
        let shift = std::mem::take(&mut state.shift);
        if self.in_reader && shift.abs() > 0.5 {
            shell.publish(Message::ReaderRowsShifted(shift));
        }
        let band = match &self.band {
            Some(shared) => shared.get(),
            None => Some((
                viewport.y - bounds.y,
                viewport.y + viewport.height - bounds.y,
            )),
        };
        if let Some(band) = band {
            state.band = Some(band);
            let slack = (band.1 - band.0) * SLACK;
            let needed = state.heights.rows_in((band.0 - slack, band.1 + slack));
            let covered = needed.is_empty()
                || (state.mounted.binary_search(&needed.start))
                    .ok()
                    .and_then(|k| state.mounted.get(k + needed.len() - 1))
                    .is_some_and(|last| *last == needed.end - 1);
            if !covered {
                state.selected.clear();
                for (((&row, built), child), node) in state
                    .mounted
                    .iter()
                    .zip(self.rows.get_mut())
                    .zip(&mut tree.children)
                    .zip(layout.children())
                {
                    let mut op = HoldsSelection(false);
                    built
                        .as_widget_mut()
                        .operate(child, node, renderer, &mut op);
                    if op.0 {
                        state.selected.push(row);
                    }
                }
                shell.invalidate_layout();
            }
        }
        for ((built, child), node) in self
            .rows
            .get_mut()
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            built.as_widget_mut().update(
                child, event, node, cursor, renderer, clipboard, shell, viewport,
            );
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
        self.rows
            .borrow()
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((built, child), node)| {
                built
                    .as_widget()
                    .mouse_interaction(child, node, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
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
        for ((built, child), node) in self
            .rows
            .borrow()
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
        {
            if node.bounds().intersects(viewport) {
                built
                    .as_widget()
                    .draw(child, renderer, theme, style, node, cursor, viewport);
            }
        }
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
            self.rows.get_mut(),
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a> From<RowColumn<'a>> for Element<'a, Message> {
    fn from(column: RowColumn<'a>) -> Self {
        Element::new(column)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heights(count: usize, spacing: f32) -> Heights {
        let mut h = Heights::default();
        h.resize(count, spacing, |_| 20.0);
        h
    }

    #[test]
    fn rows_in_covers_the_band_and_nothing_else() {
        let h = heights(100, 5.0);
        assert_eq!(h.total(), 100.0 * 25.0 - 5.0);
        assert_eq!(h.rows_in((0.0, 50.0)), 0..2);
        assert_eq!(h.rows_in((50.0, 101.0)), 2..5);
        assert_eq!(h.rows_in((2400.0, 9999.0)), 96..100);
        assert!(h.rows_in((-900.0, -1.0)).is_empty());
        assert!(h.rows_in((9000.0, 9999.0)).is_empty());
        assert_eq!(h.row_at(9000.0), 100);
    }

    #[test]
    fn a_new_height_moves_only_the_rows_below() {
        let mut h = heights(10, 0.0);
        h.height[4] = 50.0;
        h.rebuild_tops(4);
        assert_eq!(h.top[4], 80.0);
        assert_eq!(h.top[5], 130.0);
        assert_eq!(h.total(), 230.0);
    }

    #[test]
    fn an_empty_column_has_no_rows_and_no_height() {
        let h = heights(0, 8.0);
        assert_eq!(h.total(), 0.0);
        assert!(h.rows_in((0.0, 100.0)).is_empty());
    }
}
