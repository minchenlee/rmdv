//! Key presses to [`Action`]s. ⌘ shortcuts match on the Latin letter of the
//! physical key (`Key::to_latin`), so they work under a CJK layout.

use super::view::{Action, Edit, Mark, Motion};
use iced::keyboard::{self, key::Named, Key, Modifiers};

/// What a ⌘ shortcut asks the widget for, besides an [`Action`].
#[derive(Debug, PartialEq)]
pub enum KeyOutcome {
    Action(Action),
    Copy,
    Cut,
    Paste,
    /// Not the surface's key; leave it to the app.
    Ignore,
}

pub fn key_outcome(
    key: &Key,
    latin: Option<char>,
    modifiers: Modifiers,
    text: Option<&str>,
) -> KeyOutcome {
    use KeyOutcome::{Action as A, Ignore};
    let cmd = modifiers.command();
    let alt = modifiers.alt();
    let shift = modifiers.shift();
    let motion = |m| {
        A(Action::Move {
            motion: m,
            select: shift,
        })
    };
    match key {
        Key::Named(named) => match named {
            Named::ArrowLeft if cmd => motion(Motion::LineStart),
            Named::ArrowRight if cmd => motion(Motion::LineEnd),
            Named::ArrowUp if cmd => motion(Motion::DocStart),
            Named::ArrowDown if cmd => motion(Motion::DocEnd),
            Named::ArrowUp if alt && !shift && !modifiers.control() => {
                A(Action::Edit(Edit::MoveUnitUp))
            }
            Named::ArrowDown if alt && !shift && !modifiers.control() => {
                A(Action::Edit(Edit::MoveUnitDown))
            }
            Named::ArrowLeft if alt => motion(Motion::WordLeft),
            Named::ArrowRight if alt => motion(Motion::WordRight),
            Named::ArrowLeft => motion(Motion::Left),
            Named::ArrowRight => motion(Motion::Right),
            Named::ArrowUp => motion(Motion::Up),
            Named::ArrowDown => motion(Motion::Down),
            Named::Home => motion(Motion::LineStart),
            Named::End => motion(Motion::LineEnd),
            Named::PageUp => motion(Motion::PageUp),
            Named::PageDown => motion(Motion::PageDown),
            // ⇧F10, the Menu key, and on macOS ⌃↩ open the right-click menu
            // at the caret (Min, 2026-12-13).
            Named::F10 if shift && !cmd && !alt => A(Action::KeyMenu),
            Named::ContextMenu => A(Action::KeyMenu),
            Named::Enter
                if cfg!(target_os = "macos")
                    && modifiers.control()
                    && !modifiers.logo()
                    && !shift
                    && !alt =>
            {
                A(Action::KeyMenu)
            }
            Named::Enter if cmd && !shift && !alt && !modifiers.control() => {
                A(Action::Edit(Edit::CmdEnter))
            }
            Named::Enter if shift && !cmd => A(Action::Edit(Edit::LineBreak)),
            Named::Enter if !cmd => A(Action::Edit(Edit::Enter)),
            Named::Tab if cmd || alt || modifiers.control() => Ignore,
            Named::Tab if shift => A(Action::Edit(Edit::Outdent)),
            Named::Tab => A(Action::Edit(Edit::Indent)),
            Named::Backspace => backspace_outcome(cmd, alt, shift),
            Named::Delete => delete_outcome(cmd, alt, shift),
            Named::Escape => A(Action::Escape),
            Named::Space if !cmd => A(Action::Edit(Edit::Insert(" ".into()))),
            _ => Ignore,
        },
        _ if cmd => match latin.map(|c| c.to_ascii_lowercase()) {
            Some('a') if !shift => A(Action::SelectAll),
            Some('b') if !shift => A(Action::Edit(Edit::ToggleMark(Mark::Bold))),
            Some('d') if !shift && !alt => A(Action::Edit(Edit::DuplicateUnit)),
            Some('i') if !shift => A(Action::Edit(Edit::ToggleMark(Mark::Italic))),
            Some('e') if !shift => A(Action::Edit(Edit::ToggleMark(Mark::Code))),
            Some('k') if !shift => A(Action::EditLink),
            Some('x') if shift => A(Action::Edit(Edit::ToggleMark(Mark::Strike))),
            Some('z') if shift => A(Action::Edit(Edit::Redo)),
            Some('z') => A(Action::Edit(Edit::Undo)),
            Some('c') if !shift => KeyOutcome::Copy,
            Some('x') => KeyOutcome::Cut,
            Some('v') if !shift => KeyOutcome::Paste,
            _ => Ignore,
        },
        _ if modifiers.control() => {
            #[cfg(target_os = "macos")]
            if !alt {
                return match latin.map(|c| c.to_ascii_lowercase()) {
                    Some('a') => motion(Motion::LineStart),
                    Some('e') => motion(Motion::LineEnd),
                    Some('b') => motion(Motion::Left),
                    Some('f') => motion(Motion::Right),
                    Some('p') => motion(Motion::Up),
                    Some('n') => motion(Motion::Down),
                    Some('h') if !shift => A(Action::Edit(Edit::Backspace)),
                    Some('d') if !shift => A(Action::Edit(Edit::Delete)),
                    Some('k') if !shift => A(Action::Edit(Edit::DeleteLineForward)),
                    _ => Ignore,
                };
            }
            Ignore
        }
        _ => match text.filter(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
            Some(t) => A(Action::Edit(Edit::Insert(t.to_string()))),
            None => Ignore,
        },
    }
}

fn backspace_outcome(cmd: bool, alt: bool, shift: bool) -> KeyOutcome {
    use KeyOutcome::Action as A;
    if cfg!(target_os = "macos") {
        if cmd && shift {
            A(Action::Edit(Edit::DeleteUnit))
        } else if cmd {
            A(Action::Edit(Edit::DeleteLineBack))
        } else if alt {
            A(Action::Edit(Edit::DeleteWordBack))
        } else {
            A(Action::Edit(Edit::Backspace))
        }
    } else if cmd && shift {
        A(Action::Edit(Edit::DeleteLineBack))
    } else if cmd || alt {
        A(Action::Edit(Edit::DeleteWordBack))
    } else {
        A(Action::Edit(Edit::Backspace))
    }
}

fn delete_outcome(cmd: bool, alt: bool, shift: bool) -> KeyOutcome {
    use KeyOutcome::Action as A;
    if cfg!(target_os = "macos") {
        if cmd {
            A(Action::Edit(Edit::DeleteLineForward))
        } else if alt {
            A(Action::Edit(Edit::DeleteWordForward))
        } else {
            A(Action::Edit(Edit::Delete))
        }
    } else if cmd && shift {
        A(Action::Edit(Edit::DeleteLineForward))
    } else if cmd || alt {
        A(Action::Edit(Edit::DeleteWordForward))
    } else {
        A(Action::Edit(Edit::Delete))
    }
}

/// Convenience for tests and callers holding a key event.
pub fn from_event(event: &keyboard::Event) -> KeyOutcome {
    match event {
        keyboard::Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            text,
            ..
        } => key_outcome(
            key,
            key.to_latin(*physical_key),
            *modifiers,
            text.as_deref(),
        ),
        _ => KeyOutcome::Ignore,
    }
}
