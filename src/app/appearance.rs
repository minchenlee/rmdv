//! The app beside the rest of the system: which theme goes with a light and
//! a dark system, the Accessibility display options, live theme previewing,
//! native Windows title-bar tinting, and how the window looks while another
//! one is active.

use super::*;
use crate::system_look::{SystemLook, TitlebarDoubleClick};

/// Theme names joined for the Theme row: "Light: X · Dark: Y".
pub(in crate::app) struct SystemThemes {
    pub light: String,
    pub dark: String,
}

impl App {
    /// The theme goes with the system's light or dark mode. No theme saved
    /// means the system decides, as it always has at launch.
    pub(in crate::app) fn follows_system(&self) -> bool {
        self.prefs.theme.is_none()
    }

    /// The saved theme for a light or dark system; one that no longer exists
    /// gives way to the default.
    pub(in crate::app) fn system_theme(&self, dark: bool) -> theme::ThemeId {
        let saved = if dark {
            &self.prefs.dark_theme
        } else {
            &self.prefs.light_theme
        };
        saved
            .as_deref()
            .and_then(|slug| self.theme_by_slug(slug))
            .unwrap_or(theme::ThemeId::Preset(theme::system_preset(dark)))
    }

    pub(in crate::app) fn system_themes(&self) -> SystemThemes {
        SystemThemes {
            light: self.theme_label(&self.system_theme(false)),
            dark: self.theme_label(&self.system_theme(true)),
        }
    }

    /// Presets win over a custom theme with the same slug, matching
    /// `rmdv theme <slug>`.
    fn theme_by_slug(&self, slug: &str) -> Option<theme::ThemeId> {
        theme::preset_by_slug(slug)
            .map(theme::ThemeId::Preset)
            .or_else(|| {
                self.custom_themes
                    .iter()
                    .any(|t| t.slug == slug)
                    .then(|| theme::ThemeId::Custom(slug.to_string()))
            })
    }

    fn theme_label(&self, id: &theme::ThemeId) -> String {
        match id {
            theme::ThemeId::Preset(p) => p.label().to_string(),
            theme::ThemeId::Custom(slug) => self
                .custom_themes
                .iter()
                .find(|t| &t.slug == slug)
                .map_or_else(|| slug.clone(), |t| t.name.clone()),
        }
    }

    fn theme_is_dark(&self, id: &theme::ThemeId) -> bool {
        match id {
            theme::ThemeId::Preset(p) => p.is_dark(),
            theme::ThemeId::Custom(slug) => self
                .custom_themes
                .iter()
                .find(|t| &t.slug == slug)
                .is_some_and(|t| t.dark),
        }
    }

    /// Show `id`, without saving it.
    fn install_theme(&mut self, id: theme::ThemeId) -> Task<Message> {
        let typography = match &id {
            theme::ThemeId::Preset(preset) => {
                self.theme_preset = *preset;
                theme::Typography::DEFAULT
            }
            theme::ThemeId::Custom(slug) => self
                .custom_themes
                .iter()
                .find(|t| &t.slug == slug)
                .map_or(theme::Typography::DEFAULT, |t| t.typography),
        };
        self.theme_id = id;
        self.apply_palette(self.theme_palette());
        self.switch_typography(typography)
    }

    /// Open the live-preview theme picker, remembering the current theme so
    /// Esc or clicking outside restores it.
    pub(super) fn open_theme_picker(&mut self) -> Task<Message> {
        let origin = self
            .theme_preview_origin
            .clone()
            .unwrap_or_else(|| self.theme_id.clone());
        self.open_overlay(Overlay::ThemePicker);
        self.theme_preview_origin = Some(origin.clone());
        let themes = self.filtered_themes();
        let idx = themes
            .iter()
            .position(|t| t.matches_current(&origin))
            .unwrap_or(0);
        self.overlay_selected = idx;
        let focus = iced::widget::operation::focus(Self::overlay_input_id());
        let scroll = self.scroll_overlay_to_cursor_with_len(themes.len());
        Task::batch([focus, scroll])
    }

    /// Toggle the live-preview theme picker from the toolbar/sidebar button.
    pub(super) fn toggle_theme_picker(&mut self) -> Task<Message> {
        if self.overlay == Overlay::ThemePicker {
            self.overlay = Overlay::None;
            return self.revert_theme_preview();
        }
        self.open_theme_picker()
    }

    /// Temporarily apply whichever theme is currently highlighted in the theme
    /// picker without writing preferences.
    pub(super) fn preview_selected_theme(&mut self) -> Task<Message> {
        if self.overlay != Overlay::ThemePicker {
            return Task::none();
        }
        let Some(entry) = self.filtered_themes().get(self.overlay_selected).cloned() else {
            return Task::none();
        };
        let id = entry.id();
        if id == self.theme_id {
            return Task::none();
        }
        let reader = self.install_theme(id);
        Task::batch([reader, self.theme_changed()])
    }

    /// Restore the theme that was active when the live theme picker opened.
    pub(super) fn revert_theme_preview(&mut self) -> Task<Message> {
        let Some(origin) = self.theme_preview_origin.take() else {
            return Task::none();
        };
        if origin == self.theme_id {
            return Task::none();
        }
        let reader = self.install_theme(origin);
        Task::batch([reader, self.theme_changed()])
    }

    /// When the theme picker filter is cleared, snap the preview and selection
    /// back to the theme active before the picker opened.
    pub(super) fn reset_theme_preview_to_origin(&mut self) -> Task<Message> {
        let Some(origin) = self.theme_preview_origin.clone() else {
            return Task::none();
        };
        let themes = self.filtered_themes();
        let idx = themes
            .iter()
            .position(|t| t.matches_current(&origin))
            .unwrap_or(0);
        self.overlay_selected = idx;
        let scroll = self.scroll_overlay_to_cursor_with_len(themes.len());
        if origin == self.theme_id {
            return scroll;
        }
        let reader = self.install_theme(origin);
        Task::batch([reader, self.theme_changed(), scroll])
    }

    /// Re-apply the theme the last session ended with. An unknown slug (a
    /// deleted custom theme) keeps the system default.
    pub(super) fn restore_saved_theme(&mut self) {
        let id = match self.prefs.theme.as_deref() {
            Some(slug) => match self.theme_by_slug(slug) {
                Some(id) => id,
                None => return,
            },
            None => self.system_theme(self.system.dark),
        };
        // Nothing is on screen yet, so there is nothing to measure again.
        let _ = self.install_theme(id);
        self.refresh_diagram_theme_id();
    }

    /// Remember the theme just picked, as the one for its kind (light or
    /// dark). Matching the system goes on while the pick suits the system's
    /// mode now; a dark theme in a light system ends it, so the pick shows.
    pub(super) fn persist_theme(&mut self) {
        let slug = self.theme_id.slug();
        let dark = self.theme_is_dark(&self.theme_id);
        if !self.follows_system() || dark != self.system.dark {
            self.prefs.theme = Some(slug.clone());
        }
        self.remember_system_theme(dark, slug);
        self.save_prefs();
    }

    fn remember_system_theme(&mut self, dark: bool, slug: String) {
        if dark {
            self.prefs.dark_theme = Some(slug);
        } else {
            self.prefs.light_theme = Some(slug);
        }
    }

    /// What the Settings page's theme card does: while the theme matches the
    /// system, a card of the other kind picks the theme for that mode and
    /// changes nothing on screen now.
    pub(in crate::app) fn theme_card_message(&self, entry: &ThemeEntry) -> Message {
        let id = entry.id();
        if self.follows_system() && self.theme_is_dark(&id) != self.system.dark {
            Message::SetSystemTheme(id.slug())
        } else {
            entry.message()
        }
    }

    pub(super) fn set_system_theme(&mut self, slug: String) -> Task<Message> {
        let Some(id) = self.theme_by_slug(&slug) else {
            return Task::none();
        };
        let dark = self.theme_is_dark(&id);
        self.remember_system_theme(dark, slug);
        self.save_prefs();
        let mode = if dark { "dark" } else { "light" };
        self.show_toast(format!("{} in {mode} mode", self.theme_label(&id)))
    }

    /// Settings → Match system appearance.
    pub(super) fn toggle_match_system(&mut self) -> Task<Message> {
        if self.follows_system() {
            self.prefs.theme = Some(self.theme_id.slug());
            self.save_prefs();
            return Task::none();
        }
        self.prefs.theme = None;
        self.save_prefs();
        self.show_system_theme()
    }

    /// Show the theme for the system's mode now, if another one shows.
    fn show_system_theme(&mut self) -> Task<Message> {
        let id = self.system_theme(self.system.dark);
        if id == self.theme_id {
            return Task::none();
        }
        let reader = self.install_theme(id);
        Task::batch([reader, self.theme_changed()])
    }

    /// The person picked a theme: show it, save it and name it.
    pub(super) fn pick_theme(&mut self, id: theme::ThemeId) -> Task<Message> {
        self.theme_preview_origin = None;
        let label = self.theme_label(&id);
        let reader = self.install_theme(id);
        self.persist_theme();
        Task::batch([reader, self.theme_changed(), self.show_toast(label)])
    }

    /// What a new palette leaves to redo: preview heights, and diagrams drawn
    /// in the old colors.
    fn theme_changed(&mut self) -> Task<Message> {
        let changed = self.refresh_diagram_theme_id();
        let geometry = self.refresh_full_mindmap_preview_heights();
        if !changed {
            return geometry;
        }
        let assets = self.refresh_full_mindmap_preview_assets_for_theme();
        Task::batch([geometry, self.prime_diagram_cache(), assets])
    }

    /// The system reported a change, or the window came to the front.
    pub(super) fn set_system_look(&mut self, look: SystemLook) -> Task<Message> {
        if look == self.system {
            return Task::none();
        }
        let before = std::mem::replace(&mut self.system, look);
        if look.reduce_motion {
            self.end_slide();
        }
        if self.follows_system() && before.dark != look.dark {
            // Installs the palette, so a new accent or contrast comes along.
            return self.show_system_theme();
        }
        if (before.accent, before.increase_contrast) != (look.accent, look.increase_contrast) {
            self.apply_palette(self.theme_palette());
            return self.theme_changed();
        }
        Task::none()
    }

    /// Jumps and keyboard scrolling glide: the setting, unless the system
    /// asks for less motion.
    pub(in crate::app) fn glides(&self) -> bool {
        self.prefs.smooth_scroll && !self.system.reduce_motion
    }

    /// `pal` for the sidebar and the toolbar: quieter while another window
    /// is active, as in other macOS apps.
    pub(in crate::app) fn window_chrome(&self, pal: Palette) -> Palette {
        if self.window_active {
            pal
        } else {
            pal.inactive()
        }
    }

    /// Double click on the blank title bar.
    pub(super) fn titlebar_double_click(&self, action: TitlebarDoubleClick) -> Task<Message> {
        match action {
            TitlebarDoubleClick::Zoom => {
                iced::window::latest().and_then(iced::window::toggle_maximize)
            }
            TitlebarDoubleClick::Minimize => {
                iced::window::latest().and_then(|id| iced::window::minimize(id, true))
            }
            TitlebarDoubleClick::Nothing => Task::none(),
        }
    }

    /// Tell the window when the document gains or loses unsaved edits; macOS
    /// shows them as a dot in the red close button.
    pub(super) fn sync_document_edited(&mut self) -> Option<Task<Message>> {
        if !APP_DRAWS_TITLEBAR || self.edited_shown == self.dirty {
            return None;
        }
        self.edited_shown = self.dirty;
        let edited = self.dirty;
        Some(iced::window::latest().and_then(move |id| {
            iced::window::run(id, move |window| {
                crate::system_look::set_document_edited(window, edited)
            })
            .discard()
        }))
    }

    /// Push the active theme's colors to the native Windows title bar when
    /// the caption, text, border, or dark-mode bit changes.
    pub(super) fn sync_titlebar(&mut self) -> Option<Task<Message>> {
        #[cfg(not(windows))]
        {
            None
        }
        #[cfg(windows)]
        {
            let id = self.titlebar_window?;
            let caption =
                if self.full_mindmap.is_none() && self.sidebar_open && self.workspace.is_some() {
                    self.palette.sidebar
                } else {
                    self.palette.bg
                };
            let chrome = self.window_chrome(self.palette);
            let text = if self.window_active {
                chrome.fg
            } else {
                chrome.muted
            };
            let dark = theme::relative_luminance(caption) < 0.18;
            let border = theme::mix(caption, self.palette.fg, if dark { 0.14 } else { 0.18 });
            let key = (
                crate::system_look::colorref(caption),
                crate::system_look::colorref(text),
                crate::system_look::colorref(border),
                dark,
            );
            if self.titlebar_applied == Some(key) {
                return None;
            }
            self.titlebar_applied = Some(key);
            Some(
                iced::window::run(id, move |window| {
                    crate::system_look::set_titlebar_colors(window, caption, text, border, dark);
                })
                .discard(),
            )
        }
    }
}
