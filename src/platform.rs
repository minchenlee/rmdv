//! What keys and the system's file manager are called on this system.
//!
//! The app writes shortcuts the way macOS shows them (`⌘⇧P`), in one place
//! each. Elsewhere [`keys`] spells them out where they are drawn: ⌘ is Ctrl
//! there, as in the key map (`Modifiers::command`).

use std::borrow::Cow;
use std::path::Path;

/// Shows the file or folder at `path`, selected, in the file manager. An
/// error means that the file manager could not be started.
pub fn reveal(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let started = std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn()
        .map(|_| ());
    #[cfg(windows)]
    let started = {
        use std::os::windows::process::CommandExt;
        // Explorer takes no `\\?\` path, and wants the quotes inside its option.
        let path = path.to_string_lossy();
        let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
        std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{path}\""))
            .spawn()
            .map(|_| ())
    };
    #[cfg(not(any(target_os = "macos", windows)))]
    let started = {
        // Waits for the file manager's answer, away from the update thread.
        let path = path.to_path_buf();
        std::thread::Builder::new()
            .name("reveal-file".into())
            .spawn(move || {
                if !select_over_dbus(&path) {
                    let _ = open::that_detached(path.parent().unwrap_or(&path));
                }
            })
            .map(|_| ())
    };
    started.map_err(|error| format!("couldn't open the file manager: {error}"))
}

/// Asks the desktop's file manager (GNOME Files, Dolphin, Nemo and others
/// answer to this name) to select `path`.
#[cfg(not(any(target_os = "macos", windows)))]
fn select_over_dbus(path: &Path) -> bool {
    std::process::Command::new("dbus-send")
        .args([
            "--session",
            "--print-reply",
            "--reply-timeout=5000",
            "--dest=org.freedesktop.FileManager1",
            "/org/freedesktop/FileManager1",
            "org.freedesktop.FileManager1.ShowItems",
        ])
        .arg(format!("array:string:{}", file_uri(path)))
        .arg("string:")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// `path` as a `file://` address. Commas are escaped too: `dbus-send` splits
/// a list at them.
#[cfg(not(any(target_os = "macos", windows)))]
fn file_uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(byte as char);
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

const MAC: bool = cfg!(target_os = "macos");

/// The action that shows a file in the system's file manager.
pub const REVEAL: &str = if MAC {
    "Reveal in Finder"
} else if cfg!(windows) {
    "Show in File Explorer"
} else {
    "Show in File Manager"
};

/// [`REVEAL`] for the open file, among the app's commands.
pub const REVEAL_FILE: &str = if MAC {
    "Reveal File in Finder"
} else if cfg!(windows) {
    "Show File in File Explorer"
} else {
    "Show File in File Manager"
};

/// [`REVEAL_FILE`] as the Command Palette lists it, with its shortcut.
pub const REVEAL_FILE_COMMAND: &str = if MAC {
    "Reveal File in Finder  ⌘⌥R"
} else if cfg!(windows) {
    "Show File in File Explorer  ⌘⌥R"
} else {
    "Show File in File Manager  ⌘⌥R"
};

/// Said after [`REVEAL`].
pub const REVEALED: &str = if MAC {
    "Revealed in Finder"
} else if cfg!(windows) {
    "Shown in File Explorer"
} else {
    "Shown in the file manager"
};

/// `text` with its key symbols as this system shows them.
pub fn keys(text: &str) -> Cow<'_, str> {
    if MAC {
        Cow::Borrowed(text)
    } else {
        spelled(text)
    }
}

/// `⌘⇧P` as `Ctrl+Shift+P`, also in the middle of a sentence.
fn spelled(text: &str) -> Cow<'_, str> {
    if !text.contains(['⌘', '⌃', '⌥', '⇧', '⌫', '↩', '↵', '⏎', '⇥']) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() * 2);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '⌘' | '⌃' | '⌥' | '⇧' => {
                out.push_str(match c {
                    '⌥' => "Alt",
                    '⇧' => "Shift",
                    _ => "Ctrl",
                });
                // "⌘+scroll" has its plus sign; "⌘+" is the plus key.
                let mut rest = chars.clone();
                let written =
                    rest.next() == Some('+') && rest.next().is_some_and(char::is_alphabetic);
                if !written {
                    out.push('+');
                }
            }
            '⌫' => out.push_str("Backspace"),
            '↩' | '↵' | '⏎' => out.push_str("Enter"),
            '⇥' => out.push_str("Tab"),
            c => out.push(c),
        }
    }
    Cow::Owned(out)
}

/// The label of one key's cap. Outside macOS a modifier is a word; ⌫ is
/// known there too, and its word is too wide for a cap.
pub fn cap(symbol: &str) -> Cow<'_, str> {
    if MAC || symbol == "⌫" {
        return Cow::Borrowed(symbol);
    }
    let name = spelled(symbol);
    match name.strip_suffix('+') {
        Some(modifier) if !modifier.is_empty() => Cow::Owned(modifier.to_string()),
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_are_spelled_out_wherever_they_stand() {
        for (mac, other) in [
            ("⌘⇧P", "Ctrl+Shift+P"),
            ("⌘⌥[ and ⌘⌥] step it.", "Ctrl+Alt+[ and Ctrl+Alt+] step it."),
            ("Same as ⌘+ and ⌘−.", "Same as Ctrl++ and Ctrl+−."),
            ("pinch or ⌘+scroll zooms", "pinch or Ctrl+scroll zooms"),
            ("⇧↩", "Shift+Enter"),
            ("⌘K 0–6", "Ctrl+K 0–6"),
            ("↑↓ move · ⇥ more", "↑↓ move · Tab more"),
            ("Esc", "Esc"),
        ] {
            assert_eq!(spelled(mac), other);
            assert_eq!(keys(mac), if MAC { mac } else { other });
        }
    }

    #[test]
    fn the_command_is_the_menu_item_with_its_keys() {
        assert_eq!(REVEAL_FILE_COMMAND, format!("{REVEAL_FILE}  ⌘⌥R"));
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    #[test]
    fn a_path_becomes_an_address_dbus_send_does_not_split() {
        assert_eq!(
            file_uri(Path::new("/home/me/a, 筆記.md")),
            "file:///home/me/a%2C%20%E7%AD%86%E8%A8%98.md"
        );
    }

    #[test]
    fn a_cap_is_one_key() {
        let caps = ["⌘", "⌥", "⇧", "+", "P", "⌫", "1–9"].map(cap);
        let expected = if MAC {
            ["⌘", "⌥", "⇧", "+", "P", "⌫", "1–9"]
        } else {
            ["Ctrl", "Alt", "Shift", "+", "P", "⌫", "1–9"]
        };
        assert_eq!(caps, expected);
    }
}
