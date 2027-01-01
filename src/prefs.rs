use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const FILE_NAME: &str = "prefs.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prefs {
    #[serde(default)]
    pub auto_focus_on_nav: bool,
    #[serde(default = "default_true")]
    pub show_footer: bool,
    /// Slug of the last chosen theme (a built-in preset or a custom theme).
    /// `None` follows the system appearance, with the two themes below.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    /// Slug of the theme for a light system: the last light theme chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light_theme: Option<String>,
    /// Slug of the theme for a dark system: the last dark theme chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark_theme: Option<String>,
    /// Soft syntax colors: desaturated hues on top of any theme.
    #[serde(default)]
    pub soft_syntax: bool,
    /// Window glass (macOS): which panels let the desktop blur show through.
    #[serde(default, deserialize_with = "lenient_glass")]
    pub glass: crate::macos_vibrancy::Glass,
    /// Theme tint over the glass, kept within `macos_vibrancy::OPACITY_LEVELS`.
    #[serde(default = "default_glass_opacity")]
    pub glass_opacity: f32,
    /// Reader font-zoom factor (⌘+ / ⌘−), restored on launch.
    #[serde(
        default = "default_font_scale",
        deserialize_with = "lenient_font_scale"
    )]
    pub font_scale: f32,
    /// Body line spacing (Settings → Line spacing), a multiplier on the
    /// theme's line height.
    #[serde(default, deserialize_with = "lenient_line_spacing")]
    pub line_spacing: crate::theme::LineSpacing,
    /// Settings → Chinese characters: Simplified or Traditional shapes.
    #[serde(default, deserialize_with = "lenient_hanzi_shapes")]
    pub hanzi_shapes: crate::fonts::HanziShapes,
    /// Settings → Text font: a family of the system; `None` is Inter.
    #[serde(default, deserialize_with = "lenient_font")]
    pub text_font: Option<String>,
    /// Settings → Chinese font: a family of the system; `None` is Noto Sans.
    #[serde(default, deserialize_with = "lenient_font")]
    pub chinese_font: Option<String>,
    /// Settings → Reading width: the reading column's cap.
    #[serde(default, deserialize_with = "lenient_reading_width")]
    pub reading_width: crate::theme::ReadingWidth,
    /// Show dot files and folders in the sidebar (⌘⇧.).
    #[serde(default)]
    pub show_hidden: bool,
    /// Keyboard scrolling and jumps glide instead of cutting
    /// (Settings → Smooth scrolling).
    #[serde(default = "default_true")]
    pub smooth_scroll: bool,
    /// Resting on a link to a Markdown file or a heading previews it
    /// (Settings → Link previews).
    #[serde(default = "default_true")]
    pub link_previews: bool,
    /// Dots on files and marks in the document for what changed since it was
    /// last read. Off keeps no record of what was read.
    #[serde(default = "default_true")]
    pub show_changes: bool,
    /// Document Mindmap keeps the selected node in view while it moves.
    #[serde(default = "default_true")]
    pub mindmap_autocenter: bool,
    /// Two-finger scroll and the mouse wheel pan the mind map instead of
    /// zooming it (Settings → Scroll pans the mind map).
    #[serde(default, deserialize_with = "lenient_off")]
    pub mindmap_scroll_pans: bool,
    /// The open tabs (#90), restored on the next launch with each tab's
    /// reading position. A malformed list loads as no tabs.
    #[serde(
        default,
        deserialize_with = "lenient_tabs",
        skip_serializing_if = "crate::tabs::Tabs::is_empty"
    )]
    pub tabs: crate::tabs::Tabs,
    /// The Quick Slots of older builds (removed by #90). Kept verbatim and
    /// written back unchanged, so a downgrade still finds them; never read.
    #[serde(
        default,
        rename = "quick_slots",
        skip_serializing_if = "Option::is_none"
    )]
    pub legacy_quick_slots: Option<serde_json::Value>,
    #[serde(
        default,
        rename = "global_quick_slots",
        skip_serializing_if = "Option::is_none"
    )]
    pub legacy_global_quick_slots: Option<serde_json::Value>,
    /// When the top toolbar shows (Settings → Toolbar).
    #[serde(default, deserialize_with = "lenient_toolbar")]
    pub toolbar: ToolbarMode,
    /// Sidebar width set by dragging its divider.
    #[serde(
        default = "default_sidebar_width",
        deserialize_with = "lenient_sidebar_width"
    )]
    pub sidebar_width: f32,
    /// Height of the tab list above the file tree, set by dragging the line
    /// between them; none is the default (ten rows).
    #[serde(
        default,
        deserialize_with = "lenient_tab_list_height",
        skip_serializing_if = "Option::is_none"
    )]
    pub tab_list_height: Option<f32>,
    /// The statistic the status footer pill shows; a click cycles it.
    #[serde(default, deserialize_with = "lenient_footer_stat")]
    pub footer_stat: FooterStat,
    /// The main window's size and position (and whether it was maximized),
    /// saved after a resize or move settles and on close; restored on
    /// launch. Full screen is not saved.
    #[serde(
        default,
        deserialize_with = "lenient_window",
        skip_serializing_if = "Option::is_none"
    )]
    pub window: Option<crate::window_frame::WindowFrame>,
}

/// A missing or malformed window frame falls back to none (the default
/// launch frame) instead of failing the whole file.
fn lenient_window<'de, D>(
    deserializer: D,
) -> Result<Option<crate::window_frame::WindowFrame>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(crate::window_frame::WindowFrame::from_json(&value))
}

/// The statistic the status footer pill shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FooterStat {
    /// "N words · M min read", the original pill.
    #[default]
    WordsAndTime,
    Words,
    ReadingTime,
    Characters,
}

impl FooterStat {
    /// The statistic a click shows next.
    pub fn next(self) -> Self {
        match self {
            FooterStat::WordsAndTime => FooterStat::Words,
            FooterStat::Words => FooterStat::ReadingTime,
            FooterStat::ReadingTime => FooterStat::Characters,
            FooterStat::Characters => FooterStat::WordsAndTime,
        }
    }
}

/// An unknown footer statistic falls back to the default instead of failing
/// the whole file.
fn lenient_footer_stat<'de, D>(deserializer: D) -> Result<FooterStat, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// When the top toolbar shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolbarMode {
    /// Hidden until the pointer reaches the top edge of the window.
    OnHover,
    /// Always shown; the content sits below it. The default, so a new user
    /// sees the toolbar.
    #[default]
    Always,
}

impl ToolbarMode {
    /// The other mode.
    pub fn toggled(self) -> Self {
        match self {
            ToolbarMode::OnHover => ToolbarMode::Always,
            ToolbarMode::Always => ToolbarMode::OnHover,
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_sidebar_width() -> f32 {
    SIDEBAR_WIDTH_DEFAULT
}

/// Sidebar width limits, shared with the divider drag.
pub const SIDEBAR_WIDTH_DEFAULT: f32 = 280.0;
pub const SIDEBAR_WIDTH_MIN: f32 = 160.0;
pub const SIDEBAR_WIDTH_MAX: f32 = 600.0;

/// A missing or malformed sidebar width falls back to the default; an
/// out-of-range one is clamped. Neither fails the whole file.
fn lenient_sidebar_width<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(clamp_sidebar_width(
        value.as_f64().map_or(default_sidebar_width(), |v| v as f32),
    ))
}

/// Keeps a sidebar width finite and inside the divider's range.
pub fn clamp_sidebar_width(width: f32) -> f32 {
    if width.is_finite() {
        width.clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX)
    } else {
        default_sidebar_width()
    }
}

/// A missing, malformed, or non-positive tab list height falls back to the
/// default instead of failing the whole file.
fn lenient_tab_list_height<'de, D>(deserializer: D) -> Result<Option<f32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value
        .as_f64()
        .map(|v| v as f32)
        .filter(|v| v.is_finite() && *v > 0.0))
}

fn default_glass_opacity() -> f32 {
    crate::macos_vibrancy::DEFAULT_OPACITY
}

/// Font-zoom limits, shared with the app's ⌘+ / ⌘− handling.
pub const FONT_SCALE_MIN: f32 = 0.6;
pub const FONT_SCALE_MAX: f32 = 2.2;

fn default_font_scale() -> f32 {
    1.0
}

/// A missing, malformed, or out-of-range font scale falls back into range
/// instead of failing the whole file.
fn lenient_font_scale<'de, D>(deserializer: D) -> Result<f32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(clamp_font_scale(
        value.as_f64().map_or(default_font_scale(), |v| v as f32),
    ))
}

/// Keeps a font scale finite and inside the supported range.
pub fn clamp_font_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(FONT_SCALE_MIN, FONT_SCALE_MAX)
    } else {
        default_font_scale()
    }
}

/// An unknown or malformed line spacing falls back to Default instead of
/// failing the whole file.
fn lenient_line_spacing<'de, D>(deserializer: D) -> Result<crate::theme::LineSpacing, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// An unknown choice follows the system instead of failing the whole file.
fn lenient_hanzi_shapes<'de, D>(deserializer: D) -> Result<crate::fonts::HanziShapes, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// A font that is not a name is the bundled one.
fn lenient_font<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    let name = value.as_str().map(str::trim).filter(|n| !n.is_empty());
    Ok(name.map(str::to_owned))
}

/// An unknown or malformed reading width (an early build saved pixels)
/// falls back to Default instead of failing the whole file.
fn lenient_reading_width<'de, D>(deserializer: D) -> Result<crate::theme::ReadingWidth, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// An unknown glass mode (e.g. from a newer build) turns glass off instead of
/// failing the whole file.
fn lenient_glass<'de, D>(deserializer: D) -> Result<crate::macos_vibrancy::Glass, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// An unknown toolbar mode falls back to the default (always shown) instead
/// of failing the whole file.
fn lenient_toolbar<'de, D>(deserializer: D) -> Result<ToolbarMode, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// A malformed switch that defaults off stays off instead of failing the
/// whole file.
fn lenient_off<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value.as_bool().unwrap_or(false))
}

/// A malformed or newer-format tab list falls back to no tabs instead of
/// failing the whole file and resetting every other preference.
fn lenient_tabs<'de, D>(deserializer: D) -> Result<crate::tabs::Tabs, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value::<crate::tabs::Tabs>(value)
        .unwrap_or_default()
        .normalized())
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            auto_focus_on_nav: false,
            show_footer: true,
            theme: None,
            light_theme: None,
            dark_theme: None,
            soft_syntax: false,
            glass: crate::macos_vibrancy::Glass::Window,
            glass_opacity: crate::macos_vibrancy::DEFAULT_OPACITY,
            font_scale: default_font_scale(),
            line_spacing: crate::theme::LineSpacing::Default,
            hanzi_shapes: crate::fonts::HanziShapes::Auto,
            text_font: None,
            chinese_font: None,
            reading_width: crate::theme::ReadingWidth::Default,
            show_hidden: false,
            smooth_scroll: true,
            link_previews: true,
            show_changes: true,
            mindmap_autocenter: true,
            mindmap_scroll_pans: false,
            tabs: crate::tabs::Tabs::default(),
            legacy_quick_slots: None,
            legacy_global_quick_slots: None,
            toolbar: ToolbarMode::Always,
            sidebar_width: default_sidebar_width(),
            tab_list_height: None,
            footer_stat: FooterStat::default(),
            window: None,
        }
    }
}

pub fn store_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("rmdv").join(FILE_NAME))
}

#[cfg(test)]
pub(crate) fn production_store_path_for_tests() -> Option<PathBuf> {
    store_path()
}

pub fn load() -> Prefs {
    let Some(p) = store_path() else {
        return Prefs::default();
    };
    load_from(&p)
}

pub fn save(prefs: &Prefs) {
    let Some(p) = store_path() else {
        return;
    };
    save_to(&p, prefs);
}

/// Isolated config boundary used by tests and migration tools. Runtime calls
/// continue to use [`load`] and [`save`], while tests can point at a temporary
/// file and prove that no real user config is touched.
pub fn load_from(path: &std::path::Path) -> Prefs {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Prefs>(&s).ok())
        .unwrap_or_default()
}

pub fn save_to(path: &std::path::Path, prefs: &Prefs) {
    let prefs = {
        let mut prefs = prefs.clone();
        prefs.tabs = prefs.tabs.normalized();
        prefs
    };
    let result = serde_json::to_string_pretty(&prefs)
        .map_err(std::io::Error::other)
        .and_then(|json| crate::fs_atomic::write_atomic(path, json.as_bytes()));
    if let Err(error) = result {
        eprintln!("rmdv: could not save {}: {error}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_preferences_default_to_window_at_60_percent_and_tolerate_unknown_modes() {
        use crate::macos_vibrancy::Glass;
        // A fresh install (or a prefs file from before glass existed) gets the
        // whole-window glass at the lightest tint.
        let prefs: Prefs = serde_json::from_str("{}").unwrap();
        assert_eq!(prefs.glass, Glass::Window);
        assert_eq!(prefs.glass_opacity, 0.6);
        assert_eq!(Prefs::default().glass, Glass::Window);
        assert_eq!(Prefs::default().glass_opacity, 0.6);
        // A saved "off" stays off.
        let prefs: Prefs = serde_json::from_str(r#"{"glass":"off"}"#).unwrap();
        assert_eq!(prefs.glass, Glass::Off);
        let prefs: Prefs =
            serde_json::from_str(r#"{"glass":"window","glass_opacity":0.6}"#).unwrap();
        assert_eq!(prefs.glass, Glass::Window);
        assert_eq!(prefs.glass_opacity, 0.6);
        let prefs: Prefs = serde_json::from_str(r#"{"glass":"frosted","show_footer":false}"#)
            .expect("an unknown glass mode must not reset other preferences");
        assert_eq!(prefs.glass, Glass::Window);
        assert!(!prefs.show_footer);
    }

    #[test]
    fn reading_preferences_default_and_survive_bad_values() {
        let prefs: Prefs = serde_json::from_str(r#"{"show_footer":false}"#).unwrap();
        assert_eq!(prefs.font_scale, 1.0);
        assert!(!prefs.show_hidden);
        assert!(prefs.mindmap_autocenter);
        let prefs: Prefs = serde_json::from_str(
            r#"{"font_scale":1.21,"show_hidden":true,"mindmap_autocenter":false}"#,
        )
        .unwrap();
        assert_eq!(prefs.font_scale, 1.21);
        assert!(prefs.show_hidden);
        assert!(!prefs.mindmap_autocenter);
        let prefs: Prefs =
            serde_json::from_str(r#"{"font_scale":"big","show_footer":false}"#).unwrap();
        assert_eq!(prefs.font_scale, 1.0);
        assert!(!prefs.show_footer);
        let prefs: Prefs = serde_json::from_str(r#"{"font_scale":9.0}"#).unwrap();
        assert_eq!(prefs.font_scale, FONT_SCALE_MAX);
    }

    #[test]
    fn a_font_that_is_not_a_name_is_the_bundled_one() {
        for (json, font) in [
            ("{}", None),
            (r#"{"text_font":"Georgia"}"#, Some("Georgia")),
            (r#"{"text_font":" "}"#, None),
            (r#"{"text_font":3}"#, None),
        ] {
            let prefs: Prefs = serde_json::from_str(json).unwrap();
            assert_eq!(prefs.text_font.as_deref(), font, "{json}");
        }
    }

    #[test]
    fn hanzi_shapes_follow_the_system_when_missing_or_unknown() {
        use crate::fonts::HanziShapes;
        for (json, shapes) in [
            ("{}", HanziShapes::Auto),
            (r#"{"hanzi_shapes":"simplified"}"#, HanziShapes::Simplified),
            (
                r#"{"hanzi_shapes":"traditional"}"#,
                HanziShapes::Traditional,
            ),
            (r#"{"hanzi_shapes":"korean"}"#, HanziShapes::Auto),
        ] {
            let prefs: Prefs = serde_json::from_str(json).unwrap();
            assert_eq!(prefs.hanzi_shapes, shapes, "{json}");
        }
    }

    #[test]
    fn reading_width_defaults_when_missing_or_unknown() {
        use crate::theme::ReadingWidth;
        let prefs: Prefs = serde_json::from_str("{}").unwrap();
        assert_eq!(prefs.reading_width, ReadingWidth::Default);
        let prefs: Prefs = serde_json::from_str(r#"{"reading_width":"wide"}"#).unwrap();
        assert_eq!(prefs.reading_width, ReadingWidth::Wide);
        let prefs: Prefs = serde_json::from_str(r#"{"reading_width":"full"}"#).unwrap();
        assert_eq!(prefs.reading_width, ReadingWidth::Full);
        let prefs: Prefs =
            serde_json::from_str(r#"{"reading_width":813.0,"show_footer":false}"#).unwrap();
        assert_eq!(prefs.reading_width, ReadingWidth::Default);
        assert!(!prefs.show_footer);
        let json = serde_json::to_string(&Prefs {
            reading_width: ReadingWidth::Narrow,
            ..Prefs::default()
        })
        .unwrap();
        assert!(json.contains(r#""reading_width":"narrow""#), "{json}");
    }

    #[test]
    fn line_spacing_defaults_when_missing_or_unknown() {
        use crate::theme::LineSpacing;
        // A prefs file from before the setting existed.
        let prefs: Prefs = serde_json::from_str(r#"{"show_footer":false}"#).unwrap();
        assert_eq!(prefs.line_spacing, LineSpacing::Default);
        assert!(!prefs.show_footer);
        assert_eq!(Prefs::default().line_spacing, LineSpacing::Default);
        let prefs: Prefs = serde_json::from_str(r#"{"line_spacing":"relaxed"}"#).unwrap();
        assert_eq!(prefs.line_spacing, LineSpacing::Relaxed);
        let prefs: Prefs = serde_json::from_str(r#"{"line_spacing":"compact"}"#).unwrap();
        assert_eq!(prefs.line_spacing, LineSpacing::Compact);
        // An unknown or malformed value must not reset other preferences.
        let prefs: Prefs =
            serde_json::from_str(r#"{"line_spacing":"airy","show_footer":false}"#).unwrap();
        assert_eq!(prefs.line_spacing, LineSpacing::Default);
        assert!(!prefs.show_footer);
        let prefs: Prefs = serde_json::from_str(r#"{"line_spacing":3}"#).unwrap();
        assert_eq!(prefs.line_spacing, LineSpacing::Default);
        // Saved as a lowercase word.
        let json = serde_json::to_string(&Prefs {
            line_spacing: LineSpacing::Compact,
            ..Prefs::default()
        })
        .unwrap();
        assert!(json.contains(r#""line_spacing":"compact""#), "{json}");
    }

    #[test]
    fn toolbar_mode_defaults_to_always_and_survives_bad_values() {
        // A prefs file from before the setting existed: a new user sees the
        // toolbar.
        let prefs: Prefs = serde_json::from_str(r#"{"show_footer":false}"#).unwrap();
        assert_eq!(prefs.toolbar, ToolbarMode::Always);
        assert_eq!(Prefs::default().toolbar, ToolbarMode::Always);
        assert_eq!(ToolbarMode::default(), ToolbarMode::Always);
        // A saved choice still loads as saved.
        let prefs: Prefs = serde_json::from_str(r#"{"toolbar":"on_hover"}"#).unwrap();
        assert_eq!(prefs.toolbar, ToolbarMode::OnHover);
        let prefs: Prefs = serde_json::from_str(r#"{"toolbar":"always"}"#).unwrap();
        assert_eq!(prefs.toolbar, ToolbarMode::Always);
        // An unknown or malformed value must not reset other preferences.
        let prefs: Prefs =
            serde_json::from_str(r#"{"toolbar":"floating","show_footer":false}"#).unwrap();
        assert_eq!(prefs.toolbar, ToolbarMode::Always);
        assert!(!prefs.show_footer);
        let prefs: Prefs = serde_json::from_str(r#"{"toolbar":7,"show_footer":false}"#).unwrap();
        assert_eq!(prefs.toolbar, ToolbarMode::Always);
        assert!(!prefs.show_footer);
        let json = serde_json::to_string(&Prefs {
            toolbar: ToolbarMode::OnHover,
            ..Prefs::default()
        })
        .unwrap();
        assert!(json.contains(r#""toolbar":"on_hover""#), "{json}");
    }

    #[test]
    fn mindmap_scroll_pans_defaults_off_and_survives_bad_values() {
        // A prefs file from before the setting existed keeps today's zoom.
        let prefs: Prefs = serde_json::from_str(r#"{"show_footer":false}"#).unwrap();
        assert!(!prefs.mindmap_scroll_pans);
        assert!(!Prefs::default().mindmap_scroll_pans);
        let prefs: Prefs = serde_json::from_str(r#"{"mindmap_scroll_pans":true}"#).unwrap();
        assert!(prefs.mindmap_scroll_pans);
        // A malformed value must not reset other preferences.
        for bad in [r#""yes""#, "1", "null", "{}"] {
            let json = format!(r#"{{"mindmap_scroll_pans":{bad},"show_footer":false}}"#);
            let prefs: Prefs = serde_json::from_str(&json).unwrap_or_else(|e| panic!("{bad}: {e}"));
            assert!(!prefs.mindmap_scroll_pans, "{bad}");
            assert!(!prefs.show_footer, "{bad}");
        }
        let json = serde_json::to_string(&Prefs {
            mindmap_scroll_pans: true,
            ..Prefs::default()
        })
        .unwrap();
        assert!(json.contains(r#""mindmap_scroll_pans":true"#), "{json}");
    }

    #[test]
    fn the_window_frame_loads_leniently_and_round_trips() {
        use crate::window_frame::WindowFrame;
        // A prefs file from before the frame was saved.
        let prefs: Prefs = serde_json::from_str(r#"{"show_footer":false}"#).unwrap();
        assert_eq!(prefs.window, None);
        assert_eq!(Prefs::default().window, None);
        let prefs: Prefs = serde_json::from_str(
            r#"{"window":{"width":900,"height":600,"x":40,"y":80,"maximized":true}}"#,
        )
        .unwrap();
        assert_eq!(
            prefs.window,
            Some(WindowFrame {
                width: 900.0,
                height: 600.0,
                x: Some(40.0),
                y: Some(80.0),
                maximized: true,
            })
        );
        // A malformed frame must not reset other preferences.
        for bad in [r#""big""#, "7", "null", r#"{"width":"x","height":600}"#] {
            let json = format!(r#"{{"window":{bad},"show_footer":false}}"#);
            let prefs: Prefs = serde_json::from_str(&json).unwrap_or_else(|e| panic!("{bad}: {e}"));
            assert_eq!(prefs.window, None, "{bad}");
            assert!(!prefs.show_footer, "{bad}");
        }
        // No frame yet: nothing written. A frame round-trips.
        let json = serde_json::to_string(&Prefs::default()).unwrap();
        assert!(!json.contains(r#""window":"#), "{json}");
        let frame = WindowFrame {
            width: 1000.0,
            height: 700.0,
            x: Some(-20.0),
            y: Some(30.0),
            maximized: false,
        };
        let json = serde_json::to_string(&Prefs {
            window: Some(frame),
            ..Prefs::default()
        })
        .unwrap();
        let prefs: Prefs = serde_json::from_str(&json).unwrap();
        assert_eq!(prefs.window, Some(frame), "{json}");
    }

    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_prefs_path(label: &str) -> std::path::PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        std::env::temp_dir().join(format!(
            "rmdv-prefs-{label}-{}-{}.json",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn isolated_config_round_trip_keeps_tabs_and_their_positions() {
        let path = temp_prefs_path("tabs");
        let mut prefs = Prefs::default();
        let mut tab = crate::tabs::Tab::new("/work/notes/a.md".into(), None);
        tab.context.body_position = 0.25;
        prefs.tabs.open_after_active(tab);
        prefs
            .tabs
            .open_after_active(crate::tabs::Tab::new("/work/notes/b.md".into(), None));
        prefs.tabs.active = 0;
        save_to(&path, &prefs);
        let loaded = load_from(&path);
        assert_eq!(loaded.tabs, prefs.tabs);
        assert_eq!(loaded.tabs.tabs[0].context.body_position, 0.25);
        let _ = std::fs::remove_file(path);
    }

    /// #90: a preferences file written by a build with Quick Slots loads
    /// without losing other preferences, and its slot data is written back
    /// untouched, so a downgrade still finds it.
    #[test]
    fn an_older_quick_slots_file_loads_and_keeps_its_slots_verbatim() {
        let path = temp_prefs_path("legacy-slots");
        let raw = r#"{
            "show_footer": false,
            "quick_slots": {"banks": {"/old": {"slots": [{"relative_path": "old.md"}], "active": 0}}},
            "global_quick_slots": {"slots": [null, {"root": "/work", "relative_path": "b.md",
                "context": {"mode": "full_mindmap", "preview_position": 0.4}}], "active": 1}
        }"#;
        std::fs::write(&path, raw).unwrap();
        let loaded = load_from(&path);
        assert!(!loaded.show_footer, "other preferences still load");
        assert!(loaded.tabs.is_empty(), "slots do not become tabs");
        save_to(&path, &loaded);
        let written: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let original: serde_json::Value = serde_json::from_str(raw).unwrap();
        assert_eq!(written["quick_slots"], original["quick_slots"]);
        assert_eq!(
            written["global_quick_slots"],
            original["global_quick_slots"]
        );
        // Malformed slot data of any shape loads too.
        let odd: Prefs = serde_json::from_str(
            r#"{"show_footer":false,"quick_slots":42,"global_quick_slots":"x"}"#,
        )
        .expect("other preferences must still load");
        assert!(!odd.show_footer);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn malformed_tabs_keep_other_preferences() {
        let prefs: Prefs =
            serde_json::from_str(r#"{"show_footer":false,"tabs":{"tabs":7}}"#).unwrap();
        assert!(!prefs.show_footer);
        assert!(prefs.tabs.is_empty());
    }

    #[test]
    fn the_tab_list_height_round_trips_and_a_bad_one_is_the_default() {
        let prefs: Prefs = serde_json::from_str(r#"{"tab_list_height":180.0}"#).unwrap();
        assert_eq!(prefs.tab_list_height, Some(180.0));
        let saved = serde_json::to_string(&prefs).unwrap();
        assert!(saved.contains("\"tab_list_height\":180.0"), "{saved}");
        for bad in [r#""tall""#, "-5", "0", "null"] {
            let raw = format!(r#"{{"show_footer":false,"tab_list_height":{bad}}}"#);
            let prefs: Prefs = serde_json::from_str(&raw).unwrap();
            assert_eq!(prefs.tab_list_height, None, "{bad}");
            assert!(!prefs.show_footer, "{bad}: other preferences stay");
        }
        let unset = serde_json::to_string(&Prefs::default()).unwrap();
        assert!(!unset.contains("tab_list_height"), "{unset}");
    }
}
