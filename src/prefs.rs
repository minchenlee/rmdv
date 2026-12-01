use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const FILE_NAME: &str = "prefs.json";

/// A field missing from the file takes its [`Prefs::default`] value.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub auto_focus_on_nav: bool,
    pub show_footer: bool,
    /// Slug of the last chosen theme (a built-in preset or a custom theme).
    /// `None` follows the system appearance.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    /// Soft syntax colors: desaturated hues on top of any theme.
    pub soft_syntax: bool,
    /// Window glass (macOS): which panels let the desktop blur show through.
    #[serde(deserialize_with = "lenient")]
    pub glass: crate::macos_vibrancy::Glass,
    /// Theme tint over the glass, kept within `macos_vibrancy::OPACITY_LEVELS`.
    pub glass_opacity: f32,
    /// Reader font-zoom factor (⌘+ / ⌘−), restored on launch.
    #[serde(deserialize_with = "lenient_font_scale")]
    pub font_scale: f32,
    /// Body line spacing (Settings → Line spacing), a multiplier on the
    /// theme's line height.
    #[serde(deserialize_with = "lenient")]
    pub line_spacing: crate::theme::LineSpacing,
    /// Settings → Reading width: the reading column's cap.
    #[serde(deserialize_with = "lenient")]
    pub reading_width: crate::theme::ReadingWidth,
    /// Show dot files and folders in the sidebar (⌘⇧.).
    pub show_hidden: bool,
    /// Document Mindmap keeps the selected node in view while it moves.
    pub mindmap_autocenter: bool,
    /// Two-finger scroll and the mouse wheel pan the mind map instead of
    /// zooming it (Settings → Scroll pans the mind map).
    #[serde(deserialize_with = "lenient")]
    pub mindmap_scroll_pans: bool,
    /// The older workspace-scoped Quick Slot banks. Kept as they were and
    /// no longer written, so a downgrade still finds them; the global bank
    /// is seeded from one of them once.
    #[serde(deserialize_with = "lenient")]
    pub quick_slots: crate::quick_slots::QuickSlotsStore,
    /// The global Quick Slot bank. `None` until it is seeded; each slot
    /// names the workspace root it was assigned in.
    #[serde(
        deserialize_with = "lenient_global_quick_slots",
        skip_serializing_if = "Option::is_none"
    )]
    pub global_quick_slots: Option<crate::quick_slots::WorkspaceSlots>,
    /// When the top toolbar shows (Settings → Toolbar).
    #[serde(deserialize_with = "lenient")]
    pub toolbar: ToolbarMode,
    /// Sidebar width set by dragging its divider.
    #[serde(deserialize_with = "lenient_sidebar_width")]
    pub sidebar_width: f32,
    /// The statistic the status footer pill shows; a click cycles it.
    #[serde(deserialize_with = "lenient")]
    pub footer_stat: FooterStat,
    /// The main window's size and position (and whether it was maximized),
    /// saved after a resize or move settles and on close; restored on
    /// launch. Full screen is not saved.
    #[serde(
        deserialize_with = "lenient_window",
        skip_serializing_if = "Option::is_none"
    )]
    pub window: Option<crate::window_frame::WindowFrame>,
}

/// A malformed value, or one this build does not know, falls back to the
/// type's default instead of failing the whole file and resetting every other
/// preference: an unknown glass mode, toolbar mode, line spacing or footer
/// statistic (e.g. from a newer build), a reading width in pixels (an early
/// build saved those), a switch that is not a boolean, or a newer-format Quick
/// Slot store after a downgrade.
fn lenient<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// A missing or malformed window frame falls back to none (the default
/// launch frame) instead of failing the whole file.
fn lenient_window<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<crate::window_frame::WindowFrame>, D::Error> {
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

/// Sidebar width limits, shared with the divider drag.
pub const SIDEBAR_WIDTH_DEFAULT: f32 = 280.0;
pub const SIDEBAR_WIDTH_MIN: f32 = 160.0;
pub const SIDEBAR_WIDTH_MAX: f32 = 600.0;

/// A missing or malformed sidebar width falls back to the default; an
/// out-of-range one is clamped. Neither fails the whole file.
fn lenient_sidebar_width<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<f32, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    let width = value.as_f64().map_or(SIDEBAR_WIDTH_DEFAULT, |v| v as f32);
    Ok(clamp_sidebar_width(width))
}

/// Keeps a sidebar width finite and inside the divider's range.
pub fn clamp_sidebar_width(width: f32) -> f32 {
    if width.is_finite() {
        width.clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX)
    } else {
        SIDEBAR_WIDTH_DEFAULT
    }
}

/// Font-zoom limits, shared with the app's ⌘+ / ⌘− handling.
pub const FONT_SCALE_MIN: f32 = 0.6;
pub const FONT_SCALE_MAX: f32 = 2.2;
const FONT_SCALE_DEFAULT: f32 = 1.0;

/// A missing, malformed, or out-of-range font scale falls back into range
/// instead of failing the whole file.
fn lenient_font_scale<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    let scale = value.as_f64().map_or(FONT_SCALE_DEFAULT, |v| v as f32);
    Ok(clamp_font_scale(scale))
}

/// Keeps a font scale finite and inside the supported range.
pub fn clamp_font_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(FONT_SCALE_MIN, FONT_SCALE_MAX)
    } else {
        FONT_SCALE_DEFAULT
    }
}

/// A malformed global bank becomes an empty one (it was seeded already, so
/// it is not seeded again) instead of failing the whole file.
fn lenient_global_quick_slots<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<crate::quick_slots::WorkspaceSlots>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    if value.is_null() {
        return Ok(None);
    }
    Ok(Some(
        serde_json::from_value::<crate::quick_slots::WorkspaceSlots>(value)
            .unwrap_or_default()
            .normalized_global(),
    ))
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            auto_focus_on_nav: false,
            show_footer: true,
            theme: None,
            soft_syntax: false,
            glass: crate::macos_vibrancy::Glass::Window,
            glass_opacity: crate::macos_vibrancy::DEFAULT_OPACITY,
            font_scale: FONT_SCALE_DEFAULT,
            line_spacing: crate::theme::LineSpacing::Default,
            reading_width: crate::theme::ReadingWidth::Default,
            show_hidden: false,
            mindmap_autocenter: true,
            mindmap_scroll_pans: false,
            quick_slots: crate::quick_slots::QuickSlotsStore::default(),
            global_quick_slots: None,
            toolbar: ToolbarMode::Always,
            sidebar_width: SIDEBAR_WIDTH_DEFAULT,
            footer_stat: FooterStat::default(),
            window: None,
        }
    }
}

impl Prefs {
    /// Both Quick Slot stores normalized, as they are read and written.
    fn normalized(mut self) -> Self {
        self.quick_slots = self.quick_slots.normalized();
        self.global_quick_slots = self.global_quick_slots.map(|bank| bank.normalized_global());
        self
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
    store_path().map(|p| load_from(&p)).unwrap_or_default()
}

pub fn save(prefs: &Prefs) {
    if let Some(p) = store_path() {
        save_to(&p, prefs);
    }
}

/// Isolated config boundary used by tests and migration tools. Runtime calls
/// continue to use [`load`] and [`save`], while tests can point at a temporary
/// file and prove that no real user config is touched.
pub fn load_from(path: &std::path::Path) -> Prefs {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Prefs>(&s).ok())
        .map(Prefs::normalized)
        .unwrap_or_default()
}

pub fn save_to(path: &std::path::Path, prefs: &Prefs) {
    crate::fs_atomic::save_json(path, &prefs.clone().normalized());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick_slots::{QuickSlot, SlotContext, WorkspaceSlots};
    use std::path::Path;

    fn parse(json: &str) -> Prefs {
        serde_json::from_str(json).unwrap_or_else(|e| panic!("{json}: {e}"))
    }

    fn to_json(prefs: Prefs) -> String {
        serde_json::to_string(&prefs).unwrap()
    }

    fn slot(root: &str, relative_path: &str) -> QuickSlot {
        QuickSlot {
            root: root.into(),
            relative_path: relative_path.into(),
            context: SlotContext::default(),
        }
    }

    fn temp_store(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("rmdv-prefs-{tag}-{}-{n}.json", std::process::id()))
    }

    #[test]
    fn malformed_quick_slots_keep_other_preferences() {
        // The other preferences must still load.
        let prefs = parse(r#"{"auto_focus_on_nav":true,"show_footer":false,"quick_slots":42}"#);
        assert!(prefs.auto_focus_on_nav);
        assert!(!prefs.show_footer);
    }

    #[test]
    fn glass_preferences_default_to_window_at_60_percent_and_tolerate_unknown_modes() {
        use crate::macos_vibrancy::Glass;
        // A fresh install (or a prefs file from before glass existed) gets the
        // whole-window glass at the lightest tint.
        let prefs = parse("{}");
        assert_eq!(prefs.glass, Glass::Window);
        assert_eq!(prefs.glass_opacity, 0.6);
        assert_eq!(Prefs::default().glass, Glass::Window);
        assert_eq!(Prefs::default().glass_opacity, 0.6);
        // A saved "off" stays off.
        assert_eq!(parse(r#"{"glass":"off"}"#).glass, Glass::Off);
        let prefs = parse(r#"{"glass":"window","glass_opacity":0.6}"#);
        assert_eq!(prefs.glass, Glass::Window);
        assert_eq!(prefs.glass_opacity, 0.6);
        // An unknown glass mode must not reset other preferences.
        let prefs = parse(r#"{"glass":"frosted","show_footer":false}"#);
        assert_eq!(prefs.glass, Glass::Window);
        assert!(!prefs.show_footer);
    }

    #[test]
    fn reading_preferences_default_and_survive_bad_values() {
        let prefs = parse(r#"{"show_footer":false}"#);
        assert_eq!(prefs.font_scale, 1.0);
        assert!(!prefs.show_hidden);
        assert!(prefs.mindmap_autocenter);
        let prefs = parse(r#"{"font_scale":1.21,"show_hidden":true,"mindmap_autocenter":false}"#);
        assert_eq!(prefs.font_scale, 1.21);
        assert!(prefs.show_hidden);
        assert!(!prefs.mindmap_autocenter);
        let prefs = parse(r#"{"font_scale":"big","show_footer":false}"#);
        assert_eq!(prefs.font_scale, 1.0);
        assert!(!prefs.show_footer);
        let prefs = parse(r#"{"font_scale":9.0}"#);
        assert_eq!(prefs.font_scale, FONT_SCALE_MAX);
    }

    #[test]
    fn reading_width_defaults_when_missing_or_unknown() {
        use crate::theme::ReadingWidth;
        assert_eq!(parse("{}").reading_width, ReadingWidth::Default);
        let prefs = parse(r#"{"reading_width":"wide"}"#);
        assert_eq!(prefs.reading_width, ReadingWidth::Wide);
        let prefs = parse(r#"{"reading_width":"full"}"#);
        assert_eq!(prefs.reading_width, ReadingWidth::Full);
        let prefs = parse(r#"{"reading_width":813.0,"show_footer":false}"#);
        assert_eq!(prefs.reading_width, ReadingWidth::Default);
        assert!(!prefs.show_footer);
        let json = to_json(Prefs {
            reading_width: ReadingWidth::Narrow,
            ..Prefs::default()
        });
        assert!(json.contains(r#""reading_width":"narrow""#), "{json}");
    }

    #[test]
    fn line_spacing_defaults_when_missing_or_unknown() {
        use crate::theme::LineSpacing;
        // A prefs file from before the setting existed.
        let prefs = parse(r#"{"show_footer":false}"#);
        assert_eq!(prefs.line_spacing, LineSpacing::Default);
        assert!(!prefs.show_footer);
        assert_eq!(Prefs::default().line_spacing, LineSpacing::Default);
        let prefs = parse(r#"{"line_spacing":"relaxed"}"#);
        assert_eq!(prefs.line_spacing, LineSpacing::Relaxed);
        let prefs = parse(r#"{"line_spacing":"compact"}"#);
        assert_eq!(prefs.line_spacing, LineSpacing::Compact);
        // An unknown or malformed value must not reset other preferences.
        let prefs = parse(r#"{"line_spacing":"airy","show_footer":false}"#);
        assert_eq!(prefs.line_spacing, LineSpacing::Default);
        assert!(!prefs.show_footer);
        let prefs = parse(r#"{"line_spacing":3}"#);
        assert_eq!(prefs.line_spacing, LineSpacing::Default);
        // Saved as a lowercase word.
        let json = to_json(Prefs {
            line_spacing: LineSpacing::Compact,
            ..Prefs::default()
        });
        assert!(json.contains(r#""line_spacing":"compact""#), "{json}");
    }

    #[test]
    fn toolbar_mode_defaults_to_always_and_survives_bad_values() {
        // A prefs file from before the setting existed: a new user sees the
        // toolbar.
        let prefs = parse(r#"{"show_footer":false}"#);
        assert_eq!(prefs.toolbar, ToolbarMode::Always);
        assert_eq!(Prefs::default().toolbar, ToolbarMode::Always);
        assert_eq!(ToolbarMode::default(), ToolbarMode::Always);
        // A saved choice still loads as saved.
        let prefs = parse(r#"{"toolbar":"on_hover"}"#);
        assert_eq!(prefs.toolbar, ToolbarMode::OnHover);
        let prefs = parse(r#"{"toolbar":"always"}"#);
        assert_eq!(prefs.toolbar, ToolbarMode::Always);
        // An unknown or malformed value must not reset other preferences.
        for bad in [r#""floating""#, "7"] {
            let prefs = parse(&format!(r#"{{"toolbar":{bad},"show_footer":false}}"#));
            assert_eq!(prefs.toolbar, ToolbarMode::Always, "{bad}");
            assert!(!prefs.show_footer, "{bad}");
        }
        let json = to_json(Prefs {
            toolbar: ToolbarMode::OnHover,
            ..Prefs::default()
        });
        assert!(json.contains(r#""toolbar":"on_hover""#), "{json}");
    }

    #[test]
    fn mindmap_scroll_pans_defaults_off_and_survives_bad_values() {
        // A prefs file from before the setting existed keeps today's zoom.
        let prefs = parse(r#"{"show_footer":false}"#);
        assert!(!prefs.mindmap_scroll_pans);
        assert!(!Prefs::default().mindmap_scroll_pans);
        assert!(parse(r#"{"mindmap_scroll_pans":true}"#).mindmap_scroll_pans);
        // A malformed value must not reset other preferences.
        for bad in [r#""yes""#, "1", "null", "{}"] {
            let prefs = parse(&format!(
                r#"{{"mindmap_scroll_pans":{bad},"show_footer":false}}"#
            ));
            assert!(!prefs.mindmap_scroll_pans, "{bad}");
            assert!(!prefs.show_footer, "{bad}");
        }
        let json = to_json(Prefs {
            mindmap_scroll_pans: true,
            ..Prefs::default()
        });
        assert!(json.contains(r#""mindmap_scroll_pans":true"#), "{json}");
    }

    #[test]
    fn the_window_frame_loads_leniently_and_round_trips() {
        use crate::window_frame::WindowFrame;
        // A prefs file from before the frame was saved.
        let prefs = parse(r#"{"show_footer":false}"#);
        assert_eq!(prefs.window, None);
        assert_eq!(Prefs::default().window, None);
        let prefs =
            parse(r#"{"window":{"width":900,"height":600,"x":40,"y":80,"maximized":true}}"#);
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
            let prefs = parse(&format!(r#"{{"window":{bad},"show_footer":false}}"#));
            assert_eq!(prefs.window, None, "{bad}");
            assert!(!prefs.show_footer, "{bad}");
        }
        // No frame yet: nothing written. A frame round-trips.
        let json = to_json(Prefs::default());
        assert!(!json.contains(r#""window":"#), "{json}");
        let frame = WindowFrame {
            width: 1000.0,
            height: 700.0,
            x: Some(-20.0),
            y: Some(30.0),
            maximized: false,
        };
        let json = to_json(Prefs {
            window: Some(frame),
            ..Prefs::default()
        });
        assert_eq!(parse(&json).window, Some(frame), "{json}");
    }

    #[test]
    fn isolated_config_round_trip_never_uses_real_store() {
        let path = temp_store("test");
        let mut prefs = Prefs::default();
        let mut bank = WorkspaceSlots::default();
        bank.set(0, slot("", "notes/today.md"));
        prefs.quick_slots.put_bank(Path::new("/workspace"), bank);
        save_to(&path, &prefs);
        let loaded = load_from(&path);
        assert!(loaded
            .quick_slots
            .bank(Path::new("/workspace"))
            .occupied(0)
            .is_some());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn malformed_global_quick_slots_keep_other_preferences_and_count_as_seeded() {
        // The other preferences must still load.
        let prefs = parse(
            r#"{"show_footer":false,"global_quick_slots":42,"quick_slots":{"banks":{"/w":{"slots":[{"relative_path":"a.md"}]}}}}"#,
        );
        assert!(!prefs.show_footer);
        assert_eq!(
            prefs.global_quick_slots,
            Some(WorkspaceSlots::default()),
            "a broken bank is empty, not seeded again"
        );
        assert!(prefs
            .quick_slots
            .bank(Path::new("/w"))
            .occupied(0)
            .is_some());
        let absent = parse("{}");
        assert_eq!(absent.global_quick_slots, None, "absent: not seeded yet");
        let null = parse(r#"{"global_quick_slots":null}"#);
        assert_eq!(null.global_quick_slots, None);
    }

    #[test]
    fn the_global_bank_round_trips_beside_the_untouched_old_banks() {
        let path = temp_store("global-test");
        let mut prefs = Prefs::default();
        let mut old = WorkspaceSlots::default();
        old.set(0, slot("", "old.md"));
        prefs.quick_slots.put_bank(Path::new("/old"), old);
        let mut global = WorkspaceSlots::default();
        global.set(3, slot("/work/notes", "b.md"));
        // A global slot without a workspace root cannot open; it is dropped.
        global.set(4, slot("", "lost.md"));
        global.active = Some(3);
        prefs.global_quick_slots = Some(global);
        save_to(&path, &prefs);
        let json = std::fs::read_to_string(&path).unwrap();
        let loaded = load_from(&path);
        let global = loaded.global_quick_slots.expect("saved global bank");
        assert_eq!(
            global.occupied(3).map(|slot| slot.root.as_str()),
            Some("/work/notes")
        );
        assert_eq!(global.active, Some(3));
        assert!(global.occupied(4).is_none(), "{json}");
        assert_eq!(loaded.quick_slots, prefs.quick_slots, "old banks unchanged");
        // The old banks keep their older shape: no root field.
        let raw: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(raw["quick_slots"]["banks"]["/old"]["slots"][0]
            .get("root")
            .is_none());
        let _ = std::fs::remove_file(path);
    }
}
