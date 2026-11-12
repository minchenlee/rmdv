//! Running the format's input rules after typing (spec 6.4).

use super::format::InputRule;
use super::model::Node;

/// The ASCII character a full-width character stands for, so Markdown
/// typed with a CJK input method works without switching layouts.
pub(crate) fn halfwidth(c: char) -> char {
    todo!()
}

/// The result of a rule: the node rewritten and the caret byte after.
pub(crate) struct Fired {
    pub(crate) node: Node,
    pub(crate) caret: usize,
}

/// Tries every rule on `node` with the caret at `caret` (just after the
/// typed character).
pub(crate) fn run(rules: &[InputRule], node: &Node, caret: usize) -> Option<Fired> {
    todo!()
}
