use iced::widget::{text, Text};
use iced::{Color, Font};

pub fn font() -> Font {
    Font::with_name("lucide")
}

pub fn glyph<'a>(code: char, size: f32, color: Color) -> Text<'a> {
    text(code.to_string()).font(font()).size(size).color(color)
}

pub mod ic {
    pub const CHEVRON_RIGHT: char = '\u{e06f}';
    pub const CHEVRON_DOWN: char = '\u{e06d}';
    pub const CHEVRON_UP: char = '\u{e070}';
    pub const CHEVRON_LEFT: char = '\u{e06e}';
    pub const FOLDER: char = '\u{e0d7}';
    pub const FOLDER_OPEN: char = '\u{e247}';
    pub const FILE: char = '\u{e0c0}';
    pub const FILE_TEXT: char = '\u{e0cc}';
    pub const HOME: char = '\u{e0f5}';
    pub const ARROW_UP: char = '\u{e04a}';
    pub const ARROW_UP_FROM_LINE: char = '\u{e45a}';
    pub const ARROW_LEFT: char = '\u{e048}';
    pub const ARROW_RIGHT: char = '\u{e049}';
    pub const X: char = '\u{e1b2}';
    pub const SEARCH: char = '\u{e151}';
    pub const CIRCLE_DOT: char = '\u{e345}';
    pub const CHECK: char = '\u{e06c}';
    pub const MOON: char = '\u{e11e}';
    pub const SUN: char = '\u{e178}';
    /// The Command Palette: ⌘ on macOS, a prompt where no key has that sign.
    pub const COMMAND: char = if cfg!(target_os = "macos") {
        '\u{e09a}'
    } else {
        '\u{e181}'
    };
    /// Lucide "settings" — open the Settings page.
    pub const SETTINGS: char = '\u{e154}';
    pub const PANEL_LEFT: char = '\u{e12a}';
    /// Lucide "panel-left-close" — collapse the left sidebar.
    pub const PANEL_LEFT_CLOSE: char = '\u{e21c}';
    /// Lucide "panel-right-open" / "panel-right-close" — show or hide a
    /// right-hand panel.
    pub const PANEL_RIGHT_OPEN: char = '\u{e434}';
    pub const PANEL_RIGHT_CLOSE: char = '\u{e432}';
    /// Lucide "folder-up" — go to the parent folder.
    pub const FOLDER_UP: char = '\u{e33d}';
    pub const COPY: char = '\u{e09e}';
    /// Lucide "maximize" — used for diagram hover-zoom affordance.
    pub const ZOOM: char = '\u{e1a1}';
    /// Lucide "keyboard" — floating shortcuts-cheatsheet button.
    pub const KEYBOARD: char = '\u{e284}';
    /// Lucide "save" — write the file.
    pub const SAVE: char = '\u{e14d}';
    /// Lucide "network" — Full Mindmap Mode.
    pub const NETWORK: char = '\u{e125}';
    /// Lucide "book-open" — the Read view.
    pub const BOOK_OPEN: char = '\u{e05f}';
    /// Lucide "pencil-line" — the Edit view.
    pub const PENCIL_LINE: char = '\u{e4f0}';
    /// Lucide "git-fork" — the document Mind Map view.
    pub const GIT_FORK: char = '\u{e28d}';
    /// Lucide "plus" / "minus" — mind map Zoom In / Zoom Out.
    pub const PLUS: char = '\u{e13d}';
    pub const MINUS: char = '\u{e11c}';
    /// Lucide "scan" — mind map Zoom to Fit.
    pub const SCAN: char = '\u{e257}';
    /// Lucide "panel-left-open" — show the left sidebar.
    pub const PANEL_LEFT_OPEN: char = '\u{e21d}';
    /// Callout kinds in the reader.
    pub const INFO: char = '\u{e0f9}';
    pub const LIGHTBULB: char = '\u{e1c2}';
    /// Lucide "message-square-warning".
    pub const ALERT: char = '\u{e576}';
    pub const HELP: char = '\u{e082}';
    pub const ZAP: char = '\u{e1b4}';
    pub const BUG: char = '\u{e20c}';
    pub const LIST: char = '\u{e106}';
    pub const QUOTE: char = '\u{e239}';
}
