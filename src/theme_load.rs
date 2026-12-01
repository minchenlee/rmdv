//! Custom theme files. Schema lives at `~/.config/rmdv/themes/*.toml`
//! (XDG-respecting via `dirs::config_dir()`).
//!
//! ```toml
//! name = "My Theme"
//! dark = true
//! extends = "one-dark"          # optional, inherit from a built-in preset
//!
//! [ui]
//! bg = "#282c34"
//! accent = "#e5a06b"
//! # ... any Palette field, all optional when `extends` is set
//!
//! [syntax]
//! keyword = "#c678dd"
//! # ... any SyntaxPalette field
//!
//! [typography]                  # optional
//! body_size = 16.0
//! ```

use crate::theme::{palette_for, preset_by_slug, Palette, SyntaxPalette, ThemePreset, Typography};
use iced::Color;
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct CustomTheme {
    pub slug: String,
    pub name: String,
    pub dark: bool,
    pub palette: Palette,
    pub typography: Typography,
    pub path: PathBuf,
    pub bundled: bool,
}

#[derive(Debug, Deserialize)]
struct ThemeFile {
    name: Option<String>,
    dark: Option<bool>,
    extends: Option<String>,
    #[serde(default)]
    ui: UiSection,
    #[serde(default)]
    syntax: SyntaxSection,
    #[serde(default)]
    typography: TypographySection,
}

/// A theme-file section of optional `#hex` colors, one per listed field of
/// `$target`. The one list gives the section's schema, how it overrides a
/// base, and how it is written back, so the three cannot drift apart.
macro_rules! color_section {
    ($section:ident for $target:ty { $($field:ident),* $(,)? }) => {
        #[derive(Debug, Default, Deserialize)]
        struct $section {
            $($field: Option<String>,)*
        }

        impl $section {
            /// Set every color this section gives on `target`.
            fn apply(&self, target: &mut $target) -> Result<(), String> {
                $(if let Some(s) = &self.$field {
                    target.$field = parse_color(s)?;
                })*
                Ok(())
            }

            /// Append `target`'s colors as this section's `key = "#hex"` lines.
            fn write(target: &$target, out: &mut String) {
                $(push_color(out, stringify!($field), target.$field);)*
            }
        }
    };
}

color_section!(UiSection for Palette {
    bg, surface, surface_alt, sidebar, fg, muted, subtle, accent, accent_fg, code_bg,
    code_border, rule, selection, match_bg, match_current_bg, scroller, scroller_hover,
    indent_guide, tree_selected_bg, tree_selected_border,
});

color_section!(SyntaxSection for SyntaxPalette {
    keyword, type_, function, string, number, comment, operator, constant, variable, punctuation,
});

#[derive(Debug, Default, Deserialize)]
struct TypographySection {
    body_size: Option<f32>,
    line_height: Option<f32>,
    measure_ch: Option<u32>,
    h1_size: Option<f32>,
    h2_size: Option<f32>,
    h3_size: Option<f32>,
    h4_size: Option<f32>,
    h5_size: Option<f32>,
    h6_size: Option<f32>,
    code_size: Option<f32>,
}

/// Returns the canonical themes directory. Created lazily on first write — read
/// paths just probe existence.
pub fn themes_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("rmdv").join("themes"))
}

pub fn ensure_themes_dir() -> std::io::Result<PathBuf> {
    let dir = themes_dir()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no config dir"))?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Scan the themes directory and return every successfully parsed theme.
/// Parse errors are reported via `errors` so callers can surface them in UI.
pub fn discover(errors: &mut Vec<String>) -> Vec<CustomTheme> {
    let Some(dir) = themes_dir() else {
        return Vec::new();
    };
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if p.extension().and_then(|s| s.to_str()) != Some("toml") {
            continue;
        }
        match load_file(&p) {
            Ok(t) => out.push(t),
            Err(e) => errors.push(format!("{}: {e}", p.display())),
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

pub fn load_file(path: &Path) -> Result<CustomTheme, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let stem = path.file_stem().and_then(|s| s.to_str());
    let slug = stem.map_or_else(|| "custom".to_string(), slugify);
    parse_theme(
        &raw,
        slug,
        stem.unwrap_or("Custom"),
        path.to_path_buf(),
        false,
    )
}

include!(concat!(env!("OUT_DIR"), "/bundled_themes.rs"));

/// Returns every theme baked into the binary. Cached for the process lifetime
/// since the contents are static.
pub fn bundled() -> &'static Vec<CustomTheme> {
    use std::sync::OnceLock;
    static CELL: OnceLock<Vec<CustomTheme>> = OnceLock::new();
    CELL.get_or_init(|| {
        let theme = |(stem, body): &(&str, &str)| {
            let imp = crate::theme_import::import_base16_str(body, stem).ok()?;
            let path = PathBuf::from(format!("<bundled:{stem}>"));
            parse_theme(&imp.toml, slugify(stem), stem, path, true).ok()
        };
        let mut out: Vec<CustomTheme> = BUNDLED_BASE16.iter().filter_map(theme).collect();
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        out
    })
}

/// Build a theme from the text of a theme file. `fallback_name` names it when
/// the file gives no `name`.
fn parse_theme(
    text: &str,
    slug: String,
    fallback_name: &str,
    path: PathBuf,
    bundled: bool,
) -> Result<CustomTheme, String> {
    let file: ThemeFile = toml::from_str(text).map_err(|e| e.to_string())?;
    let base = match file.extends.as_deref() {
        Some(slug) => {
            preset_by_slug(slug).ok_or_else(|| format!("unknown `extends` preset: {slug}"))?
        }
        // Default to dark-style fg/bg sentinels; user is expected to
        // supply most fields when not extending.
        None => ThemePreset::OneDark,
    };
    let mut palette = palette_for(base);
    file.ui.apply(&mut palette)?;
    file.syntax.apply(&mut palette.syntax)?;
    Ok(CustomTheme {
        slug,
        name: file.name.unwrap_or_else(|| fallback_name.to_string()),
        dark: file.dark.unwrap_or(base.is_dark()),
        palette,
        typography: apply_typography(Typography::DEFAULT, &file.typography),
        path,
        bundled,
    })
}

fn apply_typography(base: Typography, src: &TypographySection) -> Typography {
    Typography {
        body_size: src.body_size.unwrap_or(base.body_size),
        line_height: src.line_height.unwrap_or(base.line_height),
        measure_ch: src.measure_ch.unwrap_or(base.measure_ch),
        h1_size: src.h1_size.unwrap_or(base.h1_size),
        h2_size: src.h2_size.unwrap_or(base.h2_size),
        h3_size: src.h3_size.unwrap_or(base.h3_size),
        h4_size: src.h4_size.unwrap_or(base.h4_size),
        h5_size: src.h5_size.unwrap_or(base.h5_size),
        h6_size: src.h6_size.unwrap_or(base.h6_size),
        code_size: src.code_size.unwrap_or(base.code_size),
    }
}

/// Accepts `#rgb`, `#rrggbb`, `#rrggbbaa`.
pub fn parse_color(s: &str) -> Result<Color, String> {
    let s = s.trim();
    let hex = s
        .strip_prefix('#')
        .ok_or_else(|| format!("color must start with #: {s}"))?;
    let channel = |digits: &str| u8::from_str_radix(digits, 16).map_err(|e| e.to_string());
    let (r, g, b, a) = match hex.len() {
        3 => (
            channel(&hex[0..1].repeat(2)),
            channel(&hex[1..2].repeat(2)),
            channel(&hex[2..3].repeat(2)),
            Ok(255),
        ),
        6 => (
            channel(&hex[0..2]),
            channel(&hex[2..4]),
            channel(&hex[4..6]),
            Ok(255),
        ),
        8 => (
            channel(&hex[0..2]),
            channel(&hex[2..4]),
            channel(&hex[4..6]),
            channel(&hex[6..8]),
        ),
        _ => return Err(format!("expected #rgb, #rrggbb, or #rrggbbaa: {s}")),
    };
    let unit = |v: u8| v as f32 / 255.0;
    Ok(Color::from_rgba(unit(r?), unit(g?), unit(b?), unit(a?)))
}

pub fn slugify(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_dash = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "theme".to_string()
    } else {
        out
    }
}

/// Render a `Palette` + `Typography` to TOML, optionally extending a preset.
/// Used by importers so they don't drift from the runtime schema.
pub fn write_theme_toml(
    name: &str,
    dark: bool,
    extends: Option<&str>,
    pal: &Palette,
    typo: Option<&Typography>,
) -> String {
    let mut s = String::new();
    s.push_str(&format!("name = \"{}\"\n", name.replace('"', "\\\"")));
    s.push_str(&format!("dark = {}\n", dark));
    if let Some(e) = extends {
        s.push_str(&format!("extends = \"{}\"\n", e));
    }
    s.push_str("\n[ui]\n");
    UiSection::write(pal, &mut s);
    s.push_str("\n[syntax]\n");
    SyntaxSection::write(&pal.syntax, &mut s);
    if let Some(t) = typo {
        s.push_str("\n[typography]\n");
        s.push_str(&format!("body_size = {}\n", t.body_size));
        s.push_str(&format!("line_height = {}\n", t.line_height));
        s.push_str(&format!("code_size = {}\n", t.code_size));
    }
    s
}

fn push_color(s: &mut String, key: &str, c: Color) {
    let [r, g, b, a] = [c.r, c.g, c.b, c.a].map(|v| (v * 255.0).round() as u8);
    if a == 255 {
        s.push_str(&format!("{key} = \"#{r:02x}{g:02x}{b:02x}\"\n"));
    } else {
        s.push_str(&format!("{key} = \"#{r:02x}{g:02x}{b:02x}{a:02x}\"\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_forms() {
        assert!(parse_color("#fff").is_ok());
        assert!(parse_color("#ffffff").is_ok());
        assert!(parse_color("#ffffff80").is_ok());
        assert!(parse_color("ffffff").is_err());
        assert!(parse_color("#zzzzzz").is_err());
    }

    #[test]
    fn slug_basics() {
        assert_eq!(slugify("One Dark"), "one-dark");
        assert_eq!(slugify("Tokyo Night Storm!!!"), "tokyo-night-storm");
        assert_eq!(slugify("__weird__"), "weird");
    }

    #[test]
    fn round_trip_palette() {
        let pal = palette_for(ThemePreset::Dracula);
        let txt = write_theme_toml("Dracula Clone", true, Some("dracula"), &pal, None);
        let dir = std::env::temp_dir().join(format!("rmdv-theme-test-{}.toml", std::process::id()));
        std::fs::write(&dir, &txt).unwrap();
        let loaded = load_file(&dir).unwrap();
        assert_eq!(loaded.name, "Dracula Clone");
        assert!(loaded.dark);
        let _ = std::fs::remove_file(&dir);
    }
}
