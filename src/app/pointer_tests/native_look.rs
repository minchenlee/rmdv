//! The app beside the rest of the system (MDV-062): following light and dark
//! mode, the Accessibility display options, cursors, and inactive windows.

use super::*;
use crate::system_look::{SystemLook, TitlebarDoubleClick};
use crate::theme::{ThemeId, ThemePreset};

fn light() -> SystemLook {
    SystemLook::default()
}

fn dark() -> SystemLook {
    SystemLook {
        dark: true,
        ..SystemLook::default()
    }
}

fn cleanup(app: &App) {
    let _ = std::fs::remove_file(app.prefs_persistence_path.clone().unwrap());
}

fn shown(app: &App) -> ThemeId {
    app.theme_id.clone()
}

#[test]
fn the_theme_follows_the_system_while_the_app_runs() {
    let mut app = App::default();
    assert!(app.follows_system());
    assert_eq!(shown(&app), ThemeId::Preset(ThemePreset::OneLight));
    let _ = app.set_system_look(dark());
    assert_eq!(shown(&app), ThemeId::Preset(ThemePreset::OneDark));
    assert_eq!(app.palette, crate::theme::palette_for(ThemePreset::OneDark));
    let _ = app.set_system_look(light());
    assert_eq!(shown(&app), ThemeId::Preset(ThemePreset::OneLight));
    assert_eq!(app.prefs.theme, None, "following saves no theme");
}

#[test]
fn each_mode_keeps_its_own_theme_across_launches() {
    let mut app = App::default();
    // A light theme in a light system: it shows, and matching goes on.
    let _ = app.update(Message::SetTheme(ThemePreset::GitHubLight));
    assert!(app.follows_system());
    // A dark card in Settings: nothing on screen changes now.
    let nord = ThemeEntry::Preset(ThemePreset::Nord);
    let message = app.theme_card_message(&nord);
    assert!(matches!(&message, Message::SetSystemTheme(slug) if slug == "nord"));
    let _ = app.update(message);
    assert_eq!(shown(&app), ThemeId::Preset(ThemePreset::GitHubLight));
    let _ = app.set_system_look(dark());
    assert_eq!(shown(&app), ThemeId::Preset(ThemePreset::Nord));

    let mut next = App {
        prefs: crate::prefs::load_from(app.prefs_persistence_path.as_deref().unwrap()),
        system: dark(),
        ..App::default()
    };
    next.restore_saved_theme();
    assert_eq!(shown(&next), ThemeId::Preset(ThemePreset::Nord));
    let _ = next.set_system_look(light());
    assert_eq!(shown(&next), ThemeId::Preset(ThemePreset::GitHubLight));
    cleanup(&app);
}

#[test]
fn a_theme_of_the_other_kind_shows_and_ends_matching() {
    let mut app = App::default();
    let _ = app.update(Message::SetTheme(ThemePreset::Dracula));
    assert_eq!(shown(&app), ThemeId::Preset(ThemePreset::Dracula));
    assert!(!app.follows_system());
    let _ = app.set_system_look(dark());
    let _ = app.set_system_look(light());
    assert_eq!(
        shown(&app),
        ThemeId::Preset(ThemePreset::Dracula),
        "a chosen theme stays"
    );
    // Turning matching on again uses the last theme of each kind.
    let _ = app.update(Message::ToggleMatchSystem);
    assert_eq!(shown(&app), ThemeId::Preset(ThemePreset::OneLight));
    let _ = app.set_system_look(dark());
    assert_eq!(shown(&app), ThemeId::Preset(ThemePreset::Dracula));
    // Off keeps what shows.
    let _ = app.update(Message::ToggleMatchSystem);
    let _ = app.set_system_look(light());
    assert_eq!(shown(&app), ThemeId::Preset(ThemePreset::Dracula));
    cleanup(&app);
}

#[test]
fn a_deleted_theme_gives_way_to_the_default_of_its_mode() {
    let mut app = App::default();
    app.prefs.dark_theme = Some("deleted-custom-theme".into());
    let _ = app.set_system_look(dark());
    assert_eq!(shown(&app), ThemeId::Preset(ThemePreset::OneDark));
}

#[test]
fn arrows_in_settings_stay_in_the_systems_mode_while_matching() {
    let mut app = App::default();
    let _ = app.update(Message::ToggleSettings);
    app.settings_cursor = SettingsRow::visible()
        .iter()
        .position(|row| *row == SettingsRow::Theme)
        .unwrap();
    for _ in 0..6 {
        let _ = app.update(Message::SettingsStep(1));
        assert!(!app.is_dark(), "{:?}", app.theme_id);
        assert!(app.follows_system());
    }
    assert_ne!(shown(&app), ThemeId::Preset(ThemePreset::OneLight));
    cleanup(&app);
}

#[test]
fn accessibility_options_turn_off_gliding_and_glass() {
    let mut app = App {
        glass_capable: true,
        ..App::default()
    };
    app.prefs.glass = Glass::Window;
    assert!(app.glides());
    assert_eq!(app.glass(), Glass::Window);
    let _ = app.set_system_look(SystemLook {
        reduce_motion: true,
        reduce_transparency: true,
        ..light()
    });
    assert!(!app.glides());
    assert_eq!(app.glass(), Glass::Off);
    assert!(app.prefs.smooth_scroll, "the settings themselves stay");
    assert_eq!(app.prefs.glass, Glass::Window);
    let _ = app.set_system_look(light());
    assert!(app.glides());
    assert_eq!(app.glass(), Glass::Window);
}

#[test]
fn increase_contrast_applies_at_once_and_to_later_themes() {
    let mut app = App::default();
    let strong = SystemLook {
        increase_contrast: true,
        ..light()
    };
    let _ = app.set_system_look(strong);
    let raised = |preset| crate::theme::palette_for(preset).with_increased_contrast(true);
    assert_eq!(app.palette, raised(ThemePreset::OneLight));
    let _ = app.update(Message::SetTheme(ThemePreset::SolarizedLight));
    assert_eq!(app.palette, raised(ThemePreset::SolarizedLight));
    let _ = app.set_system_look(light());
    assert_eq!(
        app.palette,
        crate::theme::palette_for(ThemePreset::SolarizedLight)
    );
    cleanup(&app);
}

#[test]
fn chrome_is_quiet_while_another_window_is_active() {
    // The glass is on by default on a Mac and tints both palettes.
    for glass in [Glass::Off, Glass::Sidebar, Glass::Window] {
        let mut app = App {
            glass_capable: true,
            ..App::default()
        };
        app.prefs.glass = glass;
        let id = iced::window::Id::unique();
        let active = app.chrome_palette();
        let document = app.view_palette();
        let _ = app.update(Message::WindowUnfocused(id));
        let inactive = app.chrome_palette();
        assert_ne!(inactive.tree_selected_bg, active.tree_selected_bg);
        assert_ne!(inactive.muted, active.muted);
        assert_eq!(app.view_palette(), document, "the document stays");
        let _ = app.update(Message::WindowFocused(id));
        assert_eq!(app.chrome_palette(), active);
    }
}

#[test]
fn controls_keep_the_arrow_and_links_show_the_hand() {
    let mut app = App::default();
    let _ = app.update(Message::FileLoaded(Ok((
        PathBuf::from("/tmp/native-look-cursor.md"),
        "[a link](https://example.com)\n".into(),
    ))));
    let mut ui = PointerUi::new();
    let gear = ui
        .text_bounds(&app, &String::from(crate::icon::ic::SETTINGS))
        .expect("the Settings button");
    assert_eq!(
        ui.move_to(&app, gear.center()).1,
        mouse::Interaction::Idle,
        "a toolbar button"
    );
    // Rich text reports no label: look for the hand in the page.
    let link = (40..200).step_by(4).find_map(|y| {
        (0..700)
            .step_by(8)
            .map(|x| Point::new(x as f32, y as f32))
            .find(|at| ui.move_to(&app, *at).1 == mouse::Interaction::Pointer)
    });
    assert!(link.is_some(), "the link shows the hand");

    let _ = app.update(Message::ToggleSettings);
    let label = ui
        .overlay_text_bounds(&app, "Compact")
        .or_else(|| ui.text_bounds(&app, "Compact"))
        .expect("a Settings segment");
    assert_ne!(
        ui.move_to(&app, label.center()).1,
        mouse::Interaction::Pointer
    );
}

#[test]
fn a_title_bar_double_click_does_what_the_system_says() {
    let app = App::default();
    let units = |action| app.titlebar_double_click(action).units();
    assert_eq!(units(TitlebarDoubleClick::Nothing), 0);
    assert!(units(TitlebarDoubleClick::Zoom) > 0);
    assert!(units(TitlebarDoubleClick::Minimize) > 0);
}

#[test]
fn a_theme_with_other_type_measures_the_reader_again() {
    let mut app = App::default();
    let mut large = crate::theme_load::bundled()[0].clone();
    large.slug = "large-type".into();
    large.dark = true;
    large.typography.body_size = 24.0;
    app.custom_themes.push(large);
    app.prefs.dark_theme = Some("large-type".into());
    let block = crate::ast::BlockId(1);

    // The same type in both themes keeps what was measured.
    app.height_cache.set_measured(block, 40.0);
    let _ = app.update(Message::SetTheme(ThemePreset::GitHubLight));
    assert!(app.height_cache.is_measured(block));

    // The system turns dark, and the dark theme has larger type.
    let _ = app.set_system_look(dark());
    assert_eq!(app.typography.body_size, 24.0);
    assert!(!app.height_cache.is_measured(block));

    // Picking a preset brings its own type back.
    app.height_cache.set_measured(block, 60.0);
    let _ = app.update(Message::SetTheme(ThemePreset::OneDark));
    assert_eq!(app.typography, crate::theme::Typography::DEFAULT);
    assert!(!app.height_cache.is_measured(block));
    cleanup(&app);
}
