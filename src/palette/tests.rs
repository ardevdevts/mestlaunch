use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use rune::{App, AppSpec, Env, Key, KeyEvent, Mods, Runtime};

use crate::app::{Effect, now_secs};
use crate::core::clipboard::ClipboardPayload;
use crate::core::file_actions::duplicate_target;
use crate::core::hotkey::Hotkey;
use crate::core::path::glob_path;
use crate::core::settings::Settings;
use crate::core::{ActionCommand, CommandView, Entry, EntryKind, EntryPayload, SettingsTab};
use crate::features::files::model::{CACHE_VERSION, FileIndex, FileRecord};
use crate::features::files::recent::RecentFiles;
use crate::palette::SelectKind;

use super::files::FilesEmptyState;
use super::{palette_view, PaletteView};

static TEST_LOCK: Mutex<()> = Mutex::new(());

fn test_runtime() -> (MutexGuard<'static, ()>, Runtime<PaletteView>) {
    test_runtime_sized((860.0, 600.0))
}

fn test_runtime_sized(size: (f32, f32)) -> (MutexGuard<'static, ()>, Runtime<PaletteView>) {
    let guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let rt = test_runtime_sized_locked(size);
    (guard, rt)
}

/// Caller must hold `TEST_LOCK`; needed when installing a process-wide platform
/// seam before constructing the palette view.
fn test_runtime_sized_locked(size: (f32, f32)) -> Runtime<PaletteView> {
    crate::runtime::init_test_profile();
    crate::runtime::reset_test_profile();
    let spec = AppSpec {
        poll: Some(PaletteView::poll),
        ..AppSpec::without_init("Mestlauch", size, palette_view)
    };
    let app = App::new(spec);
    let handle = app.handle();
    let state = PaletteView::new(handle);
    let app = app
        .init(move || state)
        .on_key_capture(PaletteView::on_key_capture)
        .on_close_request(PaletteView::on_close_request);
    let mut rt = app.headless_runtime(size, Env::new(false, 1.0));
    rt.update(|s, _| {
        s.visible = true;
    });
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    rt
}

fn key(key: Key, mods: Mods) -> KeyEvent {
    KeyEvent { key, mods }
}

fn ctrl(c: char) -> KeyEvent {
    KeyEvent {
        key: Key::Command(c),
        mods: Mods {
            ctrl: true,
            cmd: true,
            ..Mods::default()
        },
    }
}

fn open_settings_window(rt: &mut Runtime<PaletteView>) {
    rt.update(|s, tx| {
        s.open_settings_window(SettingsTab::General, tx);
    });
    rt.frame(1.0 / 30.0);
    rt.frame(1.0 / 30.0);
    assert!(rt.state.settings_window.is_some());
}

#[test]
fn kit_uses_opencode_theme_colors() {
    let settings = crate::core::settings::Settings::default();
    let kit = super::kit_for_settings(&settings);
    let theme = rune_theme_opencode::kit(true);
    assert_eq!(kit.c.page, theme.c.page);
    assert_eq!(kit.c.bg_base, theme.c.bg_base);
    assert_eq!(kit.c.layer_01, theme.c.layer_01);
    assert_eq!(kit.c.border_base, theme.c.border_base);
    assert_eq!(kit.c.text_base, theme.c.text_base);
    assert_eq!(kit.c.text_accent, theme.c.text_accent);
}

#[test]
fn palette_renders_search_and_results_and_types_into_search() {
    let (_guard, mut rt) = test_runtime();
    assert!(rt.find("search-input").is_some());
    assert!(rt.find("entry-row-0").is_some());
    rt.key(key(Key::Text("settings".into()), Mods::default()));
    rt.frame(1.0 / 30.0);
    assert_eq!(rt.state.query, "settings");
    assert!(!rt.state.flat_entries.is_empty());
    assert!(rt.find("entry-row-0").is_some());
}

#[test]
fn compact_results_grow_smoothly_from_the_search_input() {
    let settings = crate::core::settings::Settings::default();
    let outer = crate::ui::window_outer_size(
        crate::ui::sp(settings.window_width),
        crate::ui::sp(settings.window_height),
    );
    let (_guard, mut rt) = test_runtime_sized(outer);
    rt.update(|s, tx| {
        s.core.settings.compact_empty_state = true;
        s.snap_compact_layout(tx);
    });
    rt.frame(0.0);
    let header_height = crate::ui::sp(crate::ui::HEADER_HEIGHT);
    let expanded_height = crate::ui::sp(rt.state.core.settings.window_height);
    let root_height =
        |rt: &mut Runtime<PaletteView>| rt.presented("palette-root").expect("palette root").0[3];
    assert!((root_height(&mut rt) - header_height).abs() < 1.0);
    assert!(rt.find("palette-content").is_none());

    rt.key(key(Key::Text("settings".into()), Mods::default()));
    rt.frame(1.0 / 60.0);
    let first_height = root_height(&mut rt);
    assert!(
        first_height < expanded_height - 1.0,
        "results must not flash at their full height before growing: {first_height} vs {expanded_height}"
    );
    assert!(
        (first_height - rt.state.compact_panel_height()).abs() < 1.0,
        "panel height must track the compact growth progress"
    );
    assert!(rt.state.compact_motion.is_some());
    assert!(rt.find("palette-content").is_some());

    let mut previous = first_height;
    let mut saw_mid_growth = false;
    for _ in 0..90 {
        rt.frame(1.0 / 60.0);
        let height = root_height(&mut rt);
        assert!(
            height + 0.05 >= previous,
            "window should grow smoothly without shrinking: {previous} -> {height}"
        );
        if height > header_height + 1.0 && height < expanded_height - 1.0 {
            saw_mid_growth = true;
        }
        previous = height;
    }
    assert!(saw_mid_growth, "expected intermediate growth frames");
    assert!(rt.state.compact_motion.is_none());
    assert!((previous - expanded_height).abs() < 1.0);

    rt.key(key(Key::Escape, Mods::default()));
    rt.frame(1.0 / 60.0);
    let collapse_start = root_height(&mut rt);
    assert!(collapse_start <= expanded_height);
    assert!(rt.find("palette-content").is_some());
    let mut collapse_previous = collapse_start;
    for _ in 0..90 {
        rt.frame(1.0 / 60.0);
        let height = root_height(&mut rt);
        assert!(
            height <= collapse_previous + 0.05,
            "window should collapse smoothly without growing: {collapse_previous} -> {height}"
        );
        collapse_previous = height;
    }
    assert!(rt.state.compact_motion.is_none());
    assert!((collapse_previous - header_height).abs() < 1.0);
    assert!(rt.find("palette-content").is_none());
}

#[test]
fn action_panel_opens_and_closes_with_keyboard() {
    let (_guard, mut rt) = test_runtime();
    rt.key(ctrl('k'));
    rt.frame(1.0 / 30.0);
    assert!(rt.state.action_panel.is_some());
    assert!(rt.find("action-row-0").is_some());
    rt.key(key(Key::Escape, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(rt.state.action_panel.is_none());
}

#[test]
fn settings_window_renders_all_tabs_and_closes_on_escape() {
    let (_guard, mut rt) = test_runtime();
    open_settings_window(&mut rt);
    assert!(rt.shared_window_keys().iter().any(|k| *k == "settings"));

    let check = |rt: &mut Runtime<PaletteView>, key: &str| {
        rt.with_window("settings", |settings_rt| {
            settings_rt.frame(0.0);
            settings_rt.find(key).is_some()
        })
        .unwrap_or(false)
    };
    assert!(check(&mut rt, "settings-root"));
    assert!(check(&mut rt, "settings-tab-0"));
    assert!(check(&mut rt, "settings-general"));
    assert!(check(&mut rt, "record-launcher-hotkey"));
    assert!(check(&mut rt, "font-family-input"));
    assert!(check(&mut rt, "compact-empty-state-switch"));

    for (tab, key) in [
        (SettingsTab::Clipboard, "settings-clipboard"),
        (SettingsTab::Shortcuts, "settings-list"),
        (SettingsTab::Applications, "app-settings-list"),
        (SettingsTab::About, "settings-about"),
    ] {
        rt.with_window("settings", |settings_rt| {
            settings_rt.update(|s, tx| s.set_settings_tab(tab, tx));
            settings_rt.frame(1.0 / 30.0);
            assert!(
                settings_rt.find(key).is_some(),
                "expected {key} on {:?}",
                tab
            );
        })
        .unwrap();
    }

    rt.with_window("settings", |settings_rt| {
        settings_rt.key(key(Key::Escape, Mods::default()));
        settings_rt.frame(1.0 / 30.0);
    });
    rt.frame(1.0 / 30.0);
    assert!(rt.state.settings_window.is_none());
}

#[test]
fn settings_select_overlay_changes_ui_scale() {
    let (_guard, mut rt) = test_runtime();
    open_settings_window(&mut rt);
    let (x, y) = rt
        .with_window("settings", |settings_rt| {
            settings_rt.frame(0.0);
            settings_rt.find("settings-select-interface-scale-trigger")
        })
        .flatten()
        .expect("interface scale select");
    rt.with_window("settings", |settings_rt| {
        settings_rt.pointer_down(x, y);
        settings_rt.pointer_up(x, y);
        settings_rt.frame(1.0 / 30.0);
        assert_eq!(settings_rt.state.open_select, Some(SelectKind::UiScale));
        assert!(settings_rt.find("settings-select-interface-scale-content").is_some());
        let (ox, oy) = settings_rt
            .find("settings-select-interface-scale-option-1.1")
            .expect("1.1x option");
        settings_rt.pointer_down(ox, oy);
        settings_rt.pointer_up(ox, oy);
        settings_rt.frame(1.0 / 30.0);
        assert_eq!(settings_rt.state.open_select, None);
        assert!((settings_rt.state.core.settings.ui_scale - 1.1).abs() < 0.001);
    })
    .unwrap();
}

#[test]
fn alias_modal_focuses_input_and_saves_on_enter() {
    let (_guard, mut rt) = test_runtime();
    open_settings_window(&mut rt);
    rt.update(|s, tx| {
        s.set_settings_tab(SettingsTab::Shortcuts, tx);
    });
    let preference_key = rt
        .state
        .settings_entries
        .first()
        .map(|entry| entry.preference_key.clone())
        .expect("settings entry");
    rt.update(|s, tx| {
        s.execute_action(
            ActionCommand::SetAlias {
                preference_key: preference_key.clone(),
                title: "Test Entry".into(),
            },
            tx,
        );
    });
    rt.frame(1.0 / 30.0);
    // Drive the modal in the settings window.
    rt.with_window("settings", |settings_rt| {
        settings_rt.frame(0.0);
        assert!(matches!(
            settings_rt.state.modal,
            Some(super::ModalState::AliasInput { .. })
        ));
        assert!(settings_rt.find("alias-input").is_some());
    })
    .unwrap();
    // Re-execute from within the settings window so focus targets that window.
    rt.with_window("settings", |settings_rt| {
        settings_rt.update(|s, tx| {
            s.execute_action(
                ActionCommand::SetAlias {
                    preference_key: preference_key.clone(),
                    title: "Test Entry".into(),
                },
                tx,
            );
        });
        settings_rt.frame(1.0 / 30.0);
        settings_rt.key(key(Key::Text("zz".into()), Mods::default()));
        settings_rt.frame(1.0 / 30.0);
        settings_rt.key(key(Key::Enter, Mods::default()));
        settings_rt.frame(1.0 / 30.0);
        assert!(settings_rt.state.modal.is_none());
    })
    .unwrap();
    assert_eq!(
        rt.state.core.settings.aliases.get(&preference_key).map(String::as_str),
        Some("zz")
    );
}

#[test]
fn hotkey_recorder_maps_function_key_with_modifiers() {
    let (_guard, mut rt) = test_runtime();
    rt.update(|s, _| s.open_launcher_hotkey_recorder());
    rt.frame(1.0 / 30.0);
    rt.key(KeyEvent {
        key: Key::Function(9),
        mods: Mods {
            ctrl: true,
            shift: true,
            cmd: true,
            ..Mods::default()
        },
    });
    rt.frame(1.0 / 30.0);
    assert_eq!(
        rt.state.core.settings.launcher_hotkey,
        Hotkey::parse("ctrl+shift+f9").unwrap()
    );
    assert!(rt.state.modal.is_none());
    assert!(rt.state.toast.is_some());
}

#[test]
fn clipboard_view_renders_captured_item_and_escapes_back() {
    let (_guard, mut rt) = test_runtime();
    rt.update(|s, _| {
        let now = crate::app::now_secs();
        s.core.capture_clipboard(
            ClipboardPayload::Text {
                text: "hello from the test clipboard".into(),
                html: None,
                rtf: None,
            },
            Some("TestApp".into()),
            now,
        );
        s.refresh_clipboard_items();
    });
    rt.update(|s, tx| {
        s.open_clipboard_view(tx);
    });
    rt.frame(1.0 / 30.0);
    assert!(rt.state.clipboard_open);
    assert_eq!(rt.state.clipboard_items.len(), 1);
    assert!(rt.find("clipboard-header").is_some());
    assert!(rt.find("clipboard-filter-trigger").is_some());
    assert!(rt.find("clipboard-row-0").is_some());
    assert!(rt.find("clipboard-preview-scroll").is_some());
    rt.key(key(Key::Escape, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(!rt.state.clipboard_open);
    assert!(rt.find("palette-header").is_some());
}

#[test]
fn window_position_is_persisted_on_placement_and_restored() {
    let (_guard, mut rt) = test_runtime();
    let placement = rune::WindowPlacement {
        position: (420, -180),
        scale: 1.5,
        ..Default::default()
    };
    rt.update(|s, tx| {
        assert!(!s.on_placement(placement, tx));
    });
    rt.update(|s, _| s.flush_window_position_save());
    let saved = crate::storage::load_settings();
    assert_eq!(saved.window_position, Some([420.0, -180.0]));
    let restored = super::saved_window_placement(&saved).expect("saved placement restores");
    assert_eq!(restored.position, (420, -180));
    assert_eq!(restored.content_size, (0, 0));
    assert_eq!(restored.scale, 1.0);
}

#[test]
fn palette_hides_when_it_loses_focus() {
    let (_guard, mut rt) = test_runtime();
    rt.update(|s, tx| {
        s.palette_focused = true;
        s.on_focus_change(false, tx);
    });
    assert!(!rt.state.visible);
    assert!(!rt.state.palette_focused);
}

#[test]
fn window_position_flushes_when_the_palette_hides() {
    let (_guard, mut rt) = test_runtime();
    rt.update(|s, tx| {
        s.on_placement(
            rune::WindowPlacement {
                position: (64, 96),
                ..Default::default()
            },
            tx,
        );
        s.hide(tx);
    });
    assert_eq!(
        crate::storage::load_settings().window_position,
        Some([64.0, 96.0])
    );
}

#[test]
fn invalid_saved_window_positions_are_discarded() {
    let mut settings = crate::core::settings::Settings {
        window_position: Some([f32::NAN, 10.0]),
        ..Default::default()
    };
    settings.clamp_appearance();
    assert_eq!(settings.window_position, None);
    assert!(super::saved_window_placement(&settings).is_none());

    settings.window_position = Some([12.4, -8.6]);
    assert_eq!(
        super::saved_window_placement(&settings).unwrap().position,
        (12, -9)
    );
}

fn drag_titlebar_at(rt: &mut Runtime<PaletteView>, x: f32, y: f32) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    let action = rt.take_titlebar_action();
    if action.is_none() {
        rt.pointer_move(x + 12.0, y);
    }
    let action = action.or_else(|| rt.take_titlebar_action());
    rt.pointer_up(x + 12.0, y);
    assert_eq!(action, Some(rune::TitlebarAction::Drag), "drag at {x}, {y}");
}

#[test]
fn headers_allow_dragging_the_window_but_search_keeps_its_press() {
    let (_guard, mut rt) = test_runtime();
    let (header, _) = rt.presented("palette-header").expect("palette header");
    drag_titlebar_at(&mut rt, header[0] + header[2] * 0.5, header[1] + 4.0);

    let (search, _) = rt.presented("search-input").expect("search input");
    rt.pointer_move(search[0] + search[2] * 0.5, search[1] + search[3] * 0.5);
    rt.pointer_down(search[0] + search[2] * 0.5, search[1] + search[3] * 0.5);
    let action = rt.take_titlebar_action();
    if action.is_none() {
        rt.pointer_move(search[0] + search[2] * 0.5 + 12.0, search[1] + search[3] * 0.5);
    }
    assert_eq!(rt.take_titlebar_action(), None);
    rt.pointer_up(search[0] + search[2] * 0.5 + 12.0, search[1] + search[3] * 0.5);

    rt.update(|s, tx| s.open_clipboard_view(tx));
    rt.frame(1.0 / 30.0);
    let (clipboard_header, _) = rt.presented("clipboard-header").expect("clipboard header");
    drag_titlebar_at(
        &mut rt,
        clipboard_header[0] + clipboard_header[2] * 0.25,
        clipboard_header[1] + 4.0,
    );
}

#[test]
fn clipboard_filter_dropdown_opens_and_selects_filter() {
    let (_guard, mut rt) = test_runtime();
    rt.update(|s, tx| s.open_clipboard_view(tx));
    rt.frame(1.0 / 30.0);
    rt.key(key(Key::Tab, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(rt.state.clipboard_filter_open);
    assert!(rt.find("clipboard-filter-content").is_some());
    rt.key(key(Key::Down, Mods::default()));
    rt.key(key(Key::Enter, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(!rt.state.clipboard_filter_open);
    assert_eq!(
        rt.state.clipboard_filter,
        crate::core::clipboard::ClipboardFilter::Text
    );
}

#[test]
fn window_backdrop_blur_sigma_and_opacity_settings_apply() {
    let (_guard, mut rt) = test_runtime();
    let backdrop_blur = |rt: &Runtime<PaletteView>| -> f32 {
        rt.instances
            .iter()
            .find(|inst| inst.params[1] == rune::render::KIND_BACKDROP_BLUR)
            .map(|inst| inst.params[0] / inst.params[3])
            .expect("window backdrop blur instance")
    };
    assert!((backdrop_blur(&rt) - 16.0).abs() < 0.01);

    rt.update(|s, tx| {
        s.set_window_blur_sigma(32.0, tx);
        s.set_window_opacity(0.55, tx);
    });
    rt.frame(1.0 / 30.0);
    assert!((rt.state.core.settings.window_blur_sigma - 32.0).abs() < 0.001);
    assert!((rt.state.core.settings.window_opacity - 0.55).abs() < 0.001);
    assert_eq!(rt.state.window_opacity_input.text, "55");
    assert!((backdrop_blur(&rt) - 32.0).abs() < 0.01);
    if !cfg!(windows) {
        assert!((rt.state.surface_opacity() - 0.55).abs() < 0.001);
    }

    rt.update(|s, tx| s.set_window_blur_sigma(0.0, tx));
    rt.frame(1.0 / 30.0);
    assert!(rt
        .instances
        .iter()
        .all(|inst| inst.params[1] != rune::render::KIND_BACKDROP_BLUR));
}

#[test]
fn settings_window_exposes_blur_and_opacity_controls() {
    let (_guard, mut rt) = test_runtime();
    open_settings_window(&mut rt);
    rt.with_window("settings", |settings_rt| {
        settings_rt.frame(0.0);
        assert!(settings_rt
            .find("settings-select-blur-backdrop-trigger")
            .is_some());
        assert!(settings_rt.find("window-opacity-input").is_some());
        assert!(settings_rt.find("apply-window-opacity").is_some());
        assert!(settings_rt
            .find("settings-select-window-border-radius-trigger")
            .is_some());
    })
    .unwrap();
}

#[test]
fn palette_paints_window_shadow_with_backdrop_blur() {
    let (_guard, mut rt) = test_runtime();
    assert!(rt
        .instances
        .iter()
        .any(|inst| inst.params[1] == rune::render::KIND_SHADOW));

    rt.update(|s, tx| s.set_window_blur_sigma(0.0, tx));
    rt.frame(1.0 / 30.0);
    assert!(rt
        .instances
        .iter()
        .any(|inst| inst.params[1] == rune::render::KIND_SHADOW));
}

#[test]
fn window_shadow_gutter_insets_the_palette_panel() {
    let (_guard, mut rt) = test_runtime();
    let gutter = crate::ui::sp(crate::ui::window_shadow_gutter());
    let (frame, _) = rt.presented("palette-frame").expect("palette frame");
    let (root, _) = rt.presented("palette-root").expect("palette root");
    assert!((root[0] - frame[0] - gutter).abs() < 0.5);
    assert!((root[1] - frame[1] - gutter).abs() < 0.5);
    assert!(root[2] > 0.0 && root[3] > 0.0);
    assert!((frame[2] - root[2] - gutter * 2.0).abs() < 0.5);
    assert!((frame[3] - root[3] - gutter * 2.0).abs() < 0.5);

    open_settings_window(&mut rt);
    rt.with_window("settings", |settings_rt| {
        settings_rt.frame(0.0);
        let (root, _) = settings_rt.presented("settings-root").expect("settings root");
        assert!((root[0] - 0.0).abs() < 0.5);
        assert!((root[1] - 0.0).abs() < 0.5);
        assert!(root[2] > 0.0 && root[3] > 0.0);
        assert!(settings_rt
            .instances
            .iter()
            .all(|inst| inst.params[1] != rune::render::KIND_BACKDROP_BLUR));
    })
    .unwrap();
}

#[test]
fn window_radius_setting_is_configurable_and_clamped() {
    let (_guard, mut rt) = test_runtime();
    assert_eq!(rt.state.core.settings.window_radius, 16.0);

    rt.update(|s, tx| s.set_window_radius(8.0, tx));
    rt.frame(1.0 / 30.0);
    assert_eq!(rt.state.core.settings.window_radius, 8.0);
    assert_eq!(crate::storage::load_settings().window_radius, 8.0);

    let options = super::settings_controls::options_for(
        SelectKind::WindowRadius,
        &rt.state.core.settings,
    );
    assert_eq!(options.current_label, "8 px");
    assert!(options
        .choices
        .iter()
        .any(|(label, value)| label == "8 px" && value == "8"));
    assert_eq!(
        options
            .choices
            .first()
            .map(|(label, value)| (label.as_str(), value.as_str())),
        Some(("0 px", "0"))
    );

    let custom = Settings {
        window_radius: 13.0,
        ..Default::default()
    };
    let options = super::settings_controls::options_for(SelectKind::WindowRadius, &custom);
    assert_eq!(options.current_label, "13 px");
    assert!(options
        .choices
        .iter()
        .any(|(label, value)| label == "13 px" && value == "13"));

    rt.update(|s, tx| s.set_window_radius(-2.0, tx));
    assert_eq!(rt.state.core.settings.window_radius, 0.0);
    rt.update(|s, tx| s.set_window_radius(99.0, tx));
    assert_eq!(rt.state.core.settings.window_radius, 32.0);
    rt.update(|s, tx| s.set_window_radius(f32::NAN, tx));
    assert_eq!(rt.state.core.settings.window_radius, 16.0);

    let mut settings = Settings {
        window_radius: 99.0,
        ..Default::default()
    };
    settings.clamp_appearance();
    assert_eq!(settings.window_radius, 32.0);
    settings.window_radius = f32::INFINITY;
    settings.clamp_appearance();
    assert_eq!(settings.window_radius, 16.0);
}

#[test]
fn window_opacity_accepts_typed_percentages() {
    use super::settings_controls::parse_opacity_percent;
    assert_eq!(parse_opacity_percent("0"), Some(0.0));
    assert!((parse_opacity_percent("37").unwrap() - 0.37).abs() < 0.0001);
    assert_eq!(parse_opacity_percent(" 100% "), Some(1.0));
    assert_eq!(parse_opacity_percent("101"), None);
    assert_eq!(parse_opacity_percent("-1"), None);
    assert_eq!(parse_opacity_percent("abc"), None);
    assert_eq!(parse_opacity_percent(""), None);

    let mut settings = crate::core::settings::Settings::default();
    settings.window_opacity = -0.5;
    settings.clamp_appearance();
    assert_eq!(settings.window_opacity, 0.0);
    settings.window_opacity = 1.5;
    settings.clamp_appearance();
    assert_eq!(settings.window_opacity, 1.0);
}

fn files_fixture_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "mestlauch-files-view-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create files view fixture dir");
    dir
}

fn files_test_cache_path() -> PathBuf {
    crate::runtime::data_dir()
        .expect("test profile data dir")
        .join("files-index-test.json")
}

fn files_test_recent_path() -> PathBuf {
    crate::runtime::data_dir()
        .expect("test profile data dir")
        .join("files-recent-test.json")
}

fn test_file_record(path: PathBuf, is_dir: bool) -> FileRecord {
    let meta = crate::platform::FileMeta {
        is_dir,
        size_bytes: (!is_dir).then_some(12),
        created: Some(1_700_000_000),
        modified: Some(1_700_000_000),
    };
    FileRecord::from_path(path, meta, false)
}

fn seed_files_snapshot(
    rt: &mut Runtime<PaletteView>,
    scope: &Path,
    records: Vec<FileRecord>,
    recent: Vec<PathBuf>,
) {
    let settings = Settings {
        files_scopes: vec![scope.to_path_buf()],
        ..Settings::default()
    };
    let cache = FileIndex {
        version: CACHE_VERSION,
        records,
        scopes: settings.files_scopes.clone(),
        offline_scopes: Vec::new(),
        scanned_at: Some(now_secs() as u64),
        include_hidden: settings.files_include_hidden,
        ignore_code_files: settings.files_ignore_code_files,
        ignore_sdk_folders: settings.files_ignore_sdk_folders,
        ignore_patterns: settings.files_ignore_patterns.clone(),
        truncated: false,
    };
    let recent = RecentFiles {
        version: RecentFiles::VERSION,
        paths: recent,
    };
    let cache_path = files_test_cache_path();
    let recent_path = files_test_recent_path();
    crate::storage::write_json_atomic_at(&cache_path, &cache).expect("write test cache");
    crate::storage::write_json_atomic_at(&recent_path, &recent).expect("write test recent");
    rt.update(|s, _| {
        s.core.settings = settings.clone();
        let index = s.core.files_index().expect("file index service");
        index.sync_config(&settings);
        assert!(index.load_cache_from(&cache_path));
        index.load_recent_from(&recent_path);
        s.refresh_files_rows();
    });
}

fn refresh_files_cache(rt: &mut Runtime<PaletteView>, scope: &Path, records: Vec<FileRecord>) {
    let settings = Settings {
        files_scopes: vec![scope.to_path_buf()],
        ..Settings::default()
    };
    let cache = FileIndex {
        version: CACHE_VERSION,
        records,
        scopes: settings.files_scopes.clone(),
        offline_scopes: Vec::new(),
        scanned_at: Some(now_secs() as u64),
        include_hidden: settings.files_include_hidden,
        ignore_code_files: settings.files_ignore_code_files,
        ignore_sdk_folders: settings.files_ignore_sdk_folders,
        ignore_patterns: settings.files_ignore_patterns.clone(),
        truncated: false,
    };
    let cache_path = files_test_cache_path();
    crate::storage::write_json_atomic_at(&cache_path, &cache).expect("write test cache");
    rt.update(|s, tx| {
        let index = s.core.files_index().expect("file index service");
        assert!(index.load_cache_from(&cache_path));
        s.apply_effects(vec![Effect::RefreshEntries], tx);
    });
}

fn open_files_via_command(rt: &mut Runtime<PaletteView>) {
    rt.update(|s, tx| {
        let effects = s
            .core
            .execute(&ActionCommand::RunCommand("files".into()), "", now_secs());
        s.apply_effects(effects, tx);
    });
    rt.frame(1.0 / 30.0);
}

#[test]
fn files_view_opens_from_search_files_command_and_closes_back_to_root() {
    let (_guard, mut rt) = test_runtime();
    assert_eq!(
        rt.state.core.command_by_id("files").map(|command| command.title),
        Some("Search Files…".to_string())
    );
    assert_eq!(
        rt.state.core.command_by_id("files").and_then(|command| command.view),
        Some(CommandView::Files)
    );
    open_files_via_command(&mut rt);
    assert!(rt.state.files_open);
    assert!(rt.state.query.is_empty());
    assert!(
        !rt.state
            .core
            .files_index()
            .expect("file index service")
            .started(),
        "headless view tests must not scan the real $HOME"
    );
    assert!(rt.find("files-header").is_some());
    assert!(rt.find("search-input").is_some());
    assert!(rt.find("files-list").is_some());
    assert!(rt.find("files-detail").is_some());
    assert!(rt.find("files-back").is_some());
    assert!(rt.find("files-footer-back").is_none());
    assert_eq!(
        rt.state.files_empty_state(),
        Some(FilesEmptyState::NoResults)
    );

    rt.key(key(Key::Escape, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(!rt.state.files_open);
    assert!(rt.find("palette-header").is_some());
    assert!(rt.find("files-header").is_none());
}

#[test]
fn files_view_esc_clears_query_first_then_returns_to_root_search() {
    let (_guard, mut rt) = test_runtime();
    open_files_via_command(&mut rt);
    rt.key(key(Key::Text("abc".into()), Mods::default()));
    rt.frame(1.0 / 30.0);
    assert_eq!(rt.state.query, "abc");
    assert!(rt.state.files_open);

    rt.key(key(Key::Escape, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(rt.state.files_open);
    assert!(rt.state.query.is_empty());
    assert_eq!(rt.state.search_input.text, "");
    assert!(rt.find("files-header").is_some());

    rt.key(key(Key::Escape, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(!rt.state.files_open);
    assert!(rt.find("palette-header").is_some());
}

#[test]
fn files_view_shows_recent_files_first_and_enter_opens_file_or_folder() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("recent");
    let file = scope.join("notes.txt");
    let folder = scope.join("Reports");
    let records = vec![
        test_file_record(file.clone(), false),
        test_file_record(folder.clone(), true),
    ];
    seed_files_snapshot(&mut rt, &scope, records, vec![file.clone(), folder.clone()]);
    open_files_via_command(&mut rt);

    assert_eq!(rt.state.files_rows.len(), 2);
    assert_eq!(rt.state.files_rows[0].path, file);
    assert_eq!(rt.state.files_rows[1].path, folder);
    assert!(rt.find("files-row-0").is_some());
    assert!(rt.find("files-row-1").is_some());
    let detail = rt.state.files_detail.as_ref().expect("file detail");
    assert_eq!(detail.name, "notes.txt");
    assert_eq!(detail.kind, "TXT File");
    assert_eq!(detail.size, Some(12));

    rt.key(key(Key::Enter, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(!rt.state.visible);
    assert_eq!(
        rt.state
            .core
            .files_index()
            .unwrap()
            .recent()
            .first()
            .cloned(),
        Some(file.clone())
    );

    rt.update(|s, tx| s.open_files_view(tx));
    rt.frame(1.0 / 30.0);
    assert!(rt.state.files_open);
    rt.key(key(Key::Down, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert_eq!(rt.state.files_selected, 1);
    assert_eq!(rt.state.files_detail.as_ref().unwrap().kind, "Folder");
    rt.key(key(Key::Enter, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(!rt.state.visible);
    assert_eq!(
        rt.state.core.files_index().unwrap().recent().first().cloned(),
        Some(folder)
    );
}

#[test]
fn files_view_empty_query_dedupes_recent_files_and_folders_newest_first() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("recent-dedupe-view");
    let folder = scope.join("Reports");
    let file = scope.join("notes.txt");
    std::fs::create_dir_all(&folder).expect("create folder fixture");
    std::fs::write(&file, "notes").expect("write file fixture");
    seed_files_snapshot(
        &mut rt,
        &scope,
        vec![
            test_file_record(file.clone(), false),
            test_file_record(folder.clone(), true),
        ],
        vec![folder.clone(), file.clone(), folder.clone()],
    );
    open_files_via_command(&mut rt);

    let paths: Vec<&PathBuf> = rt.state.files_rows.iter().map(|row| &row.path).collect();
    assert_eq!(paths, vec![&folder, &file]);
    assert!(rt.state.files_rows[0].is_dir);
    assert!(!rt.state.files_rows[1].is_dir);
    assert_eq!(rt.state.files_detail.as_ref().unwrap().kind, "Folder");
}

#[test]
fn files_view_recent_folder_outside_index_falls_back_to_disk_metadata() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("recent-folder-fallback");
    let folder = scope.join("Archive");
    std::fs::create_dir_all(&folder).expect("create folder fixture");
    std::fs::write(scope.join("other.txt"), "other").expect("write file fixture");
    seed_files_snapshot(
        &mut rt,
        &scope,
        vec![test_file_record(scope.join("other.txt"), false)],
        vec![folder.clone()],
    );
    open_files_via_command(&mut rt);

    assert_eq!(rt.state.files_rows.len(), 1);
    assert_eq!(rt.state.files_rows[0].path, folder);
    assert!(rt.state.files_rows[0].is_dir);
    assert_eq!(rt.state.files_detail.as_ref().unwrap().kind, "Folder");
}

#[test]
fn root_search_open_updates_recent_and_empty_files_view() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("root-recent");
    let file = scope.join("notes.txt");
    let folder = scope.join("Reports");
    std::fs::write(&file, "notes").expect("write file fixture");
    std::fs::create_dir_all(&folder).expect("create folder fixture");
    std::fs::write(folder.join("summary.txt"), "summary").expect("write nested file");
    seed_inline_root_index(&mut rt, &scope);

    type_root_query(&mut rt, "notes");
    let entry = root_file_entries(&rt)
        .into_iter()
        .find(|entry| {
            matches!(
                &entry.payload,
                EntryPayload::File { path, is_dir } if path == &file && !*is_dir
            )
        })
        .expect("inline file result");
    let selected = rt
        .state
        .flat_entries
        .iter()
        .position(|ranked| ranked.entry.id == entry.id)
        .expect("inline file in flat entries");
    rt.update(|s, _| s.selected = selected);
    rt.key(key(Key::Enter, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(!rt.state.visible);
    assert_eq!(
        rt.state.core.files_index().unwrap().recent().first(),
        Some(&file)
    );

    open_files_via_command(&mut rt);
    assert_eq!(rt.state.files_rows.len(), 1);
    assert_eq!(rt.state.files_rows[0].path, file);
    assert!(!rt.state.files_rows[0].is_dir);

    rt.key(key(Key::Escape, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(!rt.state.files_open);
    type_root_query(&mut rt, "Reports");
    let entry = root_file_entries(&rt)
        .into_iter()
        .find(|entry| {
            matches!(
                &entry.payload,
                EntryPayload::File { path, is_dir } if path == &folder && *is_dir
            )
        })
        .expect("inline folder result");
    let selected = rt
        .state
        .flat_entries
        .iter()
        .position(|ranked| ranked.entry.id == entry.id)
        .expect("inline folder in flat entries");
    rt.update(|s, _| s.selected = selected);
    rt.key(key(Key::Enter, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(!rt.state.visible);
    assert_eq!(
        rt.state.core.files_index().unwrap().recent().first(),
        Some(&folder)
    );

    open_files_via_command(&mut rt);
    let paths: Vec<&PathBuf> = rt.state.files_rows.iter().map(|row| &row.path).collect();
    assert_eq!(paths, vec![&folder, &file]);
    assert!(rt.state.files_rows[0].is_dir);
    assert_eq!(rt.state.files_detail.as_ref().unwrap().kind, "Folder");
}

#[test]
fn files_view_use_actions_update_recent_and_empty_query_order() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("recent-use");
    let folder = scope.join("Reports");
    let file = scope.join("notes.txt");
    std::fs::create_dir_all(&folder).expect("create folder fixture");
    std::fs::write(&file, "notes").expect("write file fixture");
    seed_files_snapshot(
        &mut rt,
        &scope,
        vec![
            test_file_record(file.clone(), false),
            test_file_record(folder.clone(), true),
        ],
        vec![file.clone(), folder.clone()],
    );
    open_files_via_command(&mut rt);
    assert_eq!(rt.state.files_rows[0].path, file);

    rt.update(|s, tx| s.execute_action(ActionCommand::OpenInTerminal(folder.clone()), tx));
    rt.frame(1.0 / 30.0);
    assert_eq!(
        rt.state.core.files_index().unwrap().recent().first(),
        Some(&folder)
    );
    assert_eq!(rt.state.files_rows[0].path, folder);
    assert!(rt.state.files_rows[0].is_dir);
    rt.key(key(Key::Up, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert_eq!(rt.state.files_detail.as_ref().unwrap().kind, "Folder");

    rt.update(|s, tx| s.execute_action(ActionCommand::PreviewFile(file.clone()), tx));
    rt.frame(1.0 / 30.0);
    assert!(!rt.state.visible);
    assert_eq!(
        rt.state.core.files_index().unwrap().recent().first(),
        Some(&file)
    );

    open_files_via_command(&mut rt);
    assert_eq!(rt.state.files_rows[0].path, file);
    assert_eq!(rt.state.files_rows[1].path, folder);

    rt.update(|s, tx| s.execute_action(ActionCommand::RevealFilePath(folder.clone()), tx));
    rt.frame(1.0 / 30.0);
    assert_eq!(
        rt.state.core.files_index().unwrap().recent().first(),
        Some(&folder)
    );
    assert_eq!(rt.state.files_rows[0].path, folder);
}

#[test]
fn non_file_reveal_does_not_update_recent_entries() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("recent-non-file-reveal");
    let folder = scope.join("Reports");
    let file = scope.join("notes.txt");
    std::fs::create_dir_all(&folder).expect("create folder fixture");
    std::fs::write(&file, "notes").expect("write file fixture");
    seed_files_snapshot(
        &mut rt,
        &scope,
        vec![
            test_file_record(file.clone(), false),
            test_file_record(folder.clone(), true),
        ],
        vec![file.clone(), folder.clone()],
    );
    open_files_via_command(&mut rt);
    let baseline = rt.state.core.files_index().unwrap().recent();

    for path in [
        crate::storage::settings_path(),
        PathBuf::from("/usr/share/applications/demo.desktop"),
    ] {
        rt.update(|s, tx| {
            let effects = s.core.execute(&ActionCommand::RevealPath(path), "", now_secs());
            s.apply_effects(effects, tx);
        });
        rt.frame(1.0 / 30.0);
    }

    assert_eq!(rt.state.core.files_index().unwrap().recent(), baseline);
    let paths: Vec<&PathBuf> = rt.state.files_rows.iter().map(|row| &row.path).collect();
    assert_eq!(paths, vec![&file, &folder]);
}

#[test]
fn files_view_selection_preserves_path_and_falls_to_neighbor_on_refresh() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("selection");
    let a = scope.join("a.txt");
    let b = scope.join("b.txt");
    let c = scope.join("c.txt");
    let prefix = scope.join("t0.txt");
    seed_files_snapshot(
        &mut rt,
        &scope,
        vec![
            test_file_record(a.clone(), false),
            test_file_record(b.clone(), false),
            test_file_record(c.clone(), false),
        ],
        Vec::new(),
    );
    open_files_via_command(&mut rt);
    rt.key(key(Key::Text("t".into()), Mods::default()));
    rt.frame(1.0 / 30.0);
    assert_eq!(rt.state.files_rows.len(), 3);
    rt.key(key(Key::Down, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert_eq!(rt.state.files_selected, 1);
    assert_eq!(rt.state.files_detail.as_ref().unwrap().name, "b.txt");

    // A new higher-ranked row pushes b.txt down; selection stays on its path.
    refresh_files_cache(
        &mut rt,
        &scope,
        vec![
            test_file_record(prefix.clone(), false),
            test_file_record(a.clone(), false),
            test_file_record(b.clone(), false),
            test_file_record(c.clone(), false),
        ],
    );
    let moved_index = rt
        .state
        .files_rows
        .iter()
        .position(|row| row.path == b)
        .expect("b.txt remains in results");
    assert!(moved_index > 1);
    assert_eq!(rt.state.files_selected, moved_index);
    assert_eq!(rt.state.files_detail.as_ref().unwrap().name, "b.txt");

    // When b.txt disappears, selection falls to the neighboring row.
    refresh_files_cache(
        &mut rt,
        &scope,
        vec![
            test_file_record(prefix, false),
            test_file_record(a, false),
            test_file_record(c.clone(), false),
        ],
    );
    assert_eq!(rt.state.files_rows.get(rt.state.files_selected).map(|row| row.path.clone()), Some(c));
}

#[test]
fn files_view_poll_refreshes_in_place_on_index_revision_and_keeps_selection() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("poll-refresh");
    let a = scope.join("a.txt");
    let b = scope.join("b.txt");
    let c = scope.join("c.txt");
    seed_files_snapshot(
        &mut rt,
        &scope,
        vec![test_file_record(a.clone(), false), test_file_record(b.clone(), false)],
        Vec::new(),
    );
    open_files_via_command(&mut rt);
    rt.key(key(Key::Text("t".into()), Mods::default()));
    rt.frame(1.0 / 30.0);
    rt.key(key(Key::Down, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert_eq!(rt.state.files_rows[rt.state.files_selected].path, b);
    let revision_before = rt.state.files_index_revision;

    // Publish a new snapshot while the view is open, without an explicit
    // Effect::RefreshEntries. Polling must detect the revision and re-filter.
    let cache = FileIndex {
        version: CACHE_VERSION,
        records: vec![
            test_file_record(a.clone(), false),
            test_file_record(b.clone(), false),
            test_file_record(c, false),
        ],
        scopes: vec![scope.clone()],
        offline_scopes: Vec::new(),
        scanned_at: Some(now_secs() as u64),
        include_hidden: false,
        ignore_code_files: false,
        ignore_sdk_folders: false,
        ignore_patterns: Vec::new(),
        truncated: false,
    };
    let cache_path = files_test_cache_path();
    crate::storage::write_json_atomic_at(&cache_path, &cache).expect("write refreshed cache");
    rt.update(|s, _| {
        let index = s.core.files_index().expect("file index service");
        assert!(index.load_cache_from(&cache_path));
        assert!(index.revision() > revision_before);
    });
    rt.frame(1.0 / 30.0);

    assert_eq!(rt.state.files_rows.len(), 3);
    assert_eq!(rt.state.files_rows[rt.state.files_selected].path, b);
    assert_eq!(
        rt.state.files_index_revision,
        rt.state.core.files_index().unwrap().revision()
    );
}

#[test]
fn files_view_empty_states_and_lazy_index_start_with_temp_scope() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("lazy");
    std::fs::write(scope.join("alpha.txt"), "hello").expect("write fixture file");

    // No scopes configured -> prompting empty state.
    rt.update(|s, _| s.core.settings.files_scopes.clear());
    open_files_via_command(&mut rt);
    assert_eq!(rt.state.files_empty_state(), Some(FilesEmptyState::NoScopes));
    assert!(rt.find("files-list").is_some());
    assert!(rt.find("files-row-0").is_none());

    // Cold scan in progress -> loading/indexing state.
    rt.update(|s, _| {
        s.core.settings.files_scopes = vec![scope.clone()];
        s.files_indexing = true;
        s.files_rows.clear();
        assert_eq!(s.files_empty_state(), Some(FilesEmptyState::Indexing));
    });

    rt.key(key(Key::Escape, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(!rt.state.files_open);

    // Lazy start scans only the isolated temp scope, never the real $HOME.
    let settings = Settings {
        files_scopes: vec![scope.clone()],
        ..Settings::default()
    };
    rt.update(|s, _| {
        s.core.settings = settings.clone();
        s.ensure_files_index_started_with(&settings);
    });
    let index = rt.state.core.files_index().expect("file index service");
    assert!(index.started());
    let deadline = Instant::now() + Duration::from_secs(5);
    while index.is_indexing() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!index.is_indexing());
    assert!(index.snapshot().records.iter().any(|record| {
        record.path == scope.join("alpha.txt")
    }));

    open_files_via_command(&mut rt);
    rt.key(key(Key::Text("alpha".into()), Mods::default()));
    rt.frame(1.0 / 30.0);
    assert_eq!(rt.state.files_rows.len(), 1);
    assert!(rt.find("files-row-0").is_some());
    assert_eq!(rt.state.files_detail.as_ref().unwrap().name, "alpha.txt");
}

#[test]
fn files_view_ctrl_k_opens_file_actions() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("actions");
    let file = scope.join("report.txt");
    seed_files_snapshot(
        &mut rt,
        &scope,
        vec![test_file_record(file.clone(), false)],
        vec![file],
    );
    open_files_via_command(&mut rt);
    rt.key(ctrl('k'));
    rt.frame(1.0 / 30.0);
    assert!(rt.state.action_panel.is_some());
    assert!(rt.find("action-row-0").is_some());
    assert_eq!(
        rt.state
            .action_panel
            .as_ref()
            .unwrap()
            .current_level()
            .actions[0]
            .title,
        "Open File"
    );
    rt.key(key(Key::Enter, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(!rt.state.visible);
}

fn test_icon_png() -> Vec<u8> {
    let image = image::RgbaImage::from_fn(8, 8, |x, y| {
        if (x + y) % 2 == 0 {
            image::Rgba([80, 160, 240, 255])
        } else {
            image::Rgba([0, 0, 0, 0])
        }
    });
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("encode test icon");
    png
}

struct FileIconSeamGuard;

impl Drop for FileIconSeamGuard {
    fn drop(&mut self) {
        crate::platform::clear_file_icon_extractor_for_tests();
    }
}

struct AppIconSeamGuard;

impl Drop for AppIconSeamGuard {
    fn drop(&mut self) {
        crate::platform::clear_app_icon_extractor_for_tests();
    }
}

fn install_file_icon_seam(calls: Arc<Mutex<Vec<(PathBuf, bool)>>>, png: Option<Vec<u8>>) -> FileIconSeamGuard {
    crate::platform::set_file_icon_extractor_for_tests(Arc::new(move |path, is_dir| {
        calls
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push((path.to_path_buf(), is_dir));
        if path.file_name().and_then(|name| name.to_str()) == Some("missing.xyz") {
            return None;
        }
        png.clone()
    }));
    FileIconSeamGuard
}

fn rendered_texts(rt: &mut Runtime<PaletteView>) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter_map(|element| element.text)
        .collect()
}

fn wait_for_file_icons(rt: &mut Runtime<PaletteView>, expected: usize) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while rt.state.files_icons.len() + rt.state.files_icon_failed.len() < expected
        && Instant::now() < deadline
    {
        rt.frame(1.0 / 30.0);
        std::thread::sleep(Duration::from_millis(5));
    }
    rt.frame(1.0 / 30.0);
}

#[test]
fn files_detail_pane_renders_metadata_and_degrades_on_missing_metadata() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("detail-pane");
    let pdf = scope.join("quarterly.pdf");
    let unknown = scope.join("mystery.xyz");
    let folder = scope.join("Reports");
    let records = vec![
        FileRecord::from_path(
            pdf.clone(),
            crate::platform::FileMeta {
                is_dir: false,
                size_bytes: Some(2_097_152),
                created: Some(1_700_000_000),
                modified: Some(1_700_000_100),
            },
            false,
        ),
        FileRecord::from_path(
            unknown.clone(),
            crate::platform::FileMeta {
                is_dir: false,
                size_bytes: None,
                created: None,
                modified: None,
            },
            false,
        ),
        FileRecord::from_path(
            folder.clone(),
            crate::platform::FileMeta {
                is_dir: true,
                size_bytes: Some(999),
                created: Some(1_700_000_000),
                modified: None,
            },
            false,
        ),
    ];
    seed_files_snapshot(
        &mut rt,
        &scope,
        records,
        vec![pdf.clone(), unknown.clone(), folder.clone()],
    );
    open_files_via_command(&mut rt);
    assert!(rt.find("files-detail").is_some());

    let texts = rendered_texts(&mut rt);
    assert!(texts.iter().any(|text| text == "quarterly.pdf"));
    assert!(texts.iter().any(|text| text.as_str() == pdf.display().to_string()));
    assert!(texts.iter().any(|text| text == "PDF Document"));
    assert!(texts.iter().any(|text| text == "2.0 MB"));
    let created = crate::platform::format_local_datetime(1_700_000_000.0);
    assert!(texts.iter().any(|text| text == &created));

    // Missing size and dates degrade gracefully to an em dash.
    rt.key(key(Key::Down, Mods::default()));
    rt.frame(1.0 / 30.0);
    let detail = rt.state.files_detail.as_ref().expect("file detail");
    assert_eq!(detail.name, "mystery.xyz");
    assert_eq!(detail.kind, "XYZ File");
    assert_eq!(detail.size, None);
    assert_eq!(detail.created, None);
    assert_eq!(detail.modified, None);
    let texts = rendered_texts(&mut rt);
    assert!(texts.iter().any(|text| text == "—"));

    // Folders show kind "Folder" and dates, with no file size.
    rt.key(key(Key::Down, Mods::default()));
    rt.frame(1.0 / 30.0);
    let detail = rt.state.files_detail.as_ref().expect("folder detail");
    assert_eq!(detail.kind, "Folder");
    assert!(detail.is_dir);
    assert_eq!(detail.size, None);
    let texts = rendered_texts(&mut rt);
    assert!(texts.iter().any(|text| text == "Folder"));
    assert!(texts.iter().any(|text| text == &created));
}

#[test]
fn files_detail_pane_hides_on_compact_width() {
    let (_guard, mut rt) = test_runtime_sized((500.0, 600.0));
    let scope = files_fixture_dir("compact-detail");
    let file = scope.join("notes.txt");
    seed_files_snapshot(
        &mut rt,
        &scope,
        vec![test_file_record(file.clone(), false)],
        vec![file],
    );
    open_files_via_command(&mut rt);
    assert!(rt.find("files-list").is_some());
    assert!(rt.find("files-detail").is_none());
    assert_eq!(rt.state.files_detail.as_ref().unwrap().name, "notes.txt");
}

#[test]
fn files_view_lazy_icons_use_fake_seam_and_cache_fallbacks() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let calls = Arc::new(Mutex::new(Vec::<(PathBuf, bool)>::new()));
    let _seam = install_file_icon_seam(calls.clone(), Some(test_icon_png()));
    let mut rt = test_runtime_sized_locked((860.0, 600.0));
    let scope = files_fixture_dir("lazy-icons");
    let names: Vec<String> = (0..40).map(|index| format!("f{index:02}.bin")).collect();
    let missing = scope.join("missing.xyz");
    let mut paths = vec![missing.clone()];
    let mut records = Vec::new();
    for name in &names {
        let path = scope.join(name);
        paths.push(path.clone());
        records.push(test_file_record(path, false));
    }
    records.push(test_file_record(missing.clone(), false));
    seed_files_snapshot(&mut rt, &scope, records, paths);
    open_files_via_command(&mut rt);

    // Only the initial visible window is requested, never all 41 rows eagerly.
    wait_for_file_icons(&mut rt, 24);
    let initial_calls = calls.lock().unwrap_or_else(|e| e.into_inner()).len();
    assert!(
        initial_calls <= 24,
        "lazy icon extraction must stay bounded to visible rows, got {initial_calls}"
    );
    assert!(initial_calls > 0);
    assert!(rt.state.files_icon_failed.contains(&missing));
    assert!(!rt.state.files_icons.contains_key(&missing));
    let first_path = scope.join("f00.bin");
    let png = rt
        .state
        .files_row_icon_bytes(&first_path)
        .expect("cached icon png");
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    let first_row = rt
        .state
        .files_rows
        .iter()
        .find(|row| row.path == first_path)
        .expect("first icon row");
    assert_eq!(first_row.entry.icon_png.as_deref(), Some(&*png));
    assert!(rt.state.entry_icons.contains_key(&first_row.entry.id));

    // Fallback glyphs map through ColorIcon when extraction returns None.
    let missing_row = rt
        .state
        .files_rows
        .iter()
        .find(|row| row.path == missing)
        .expect("missing icon row");
    assert!(missing_row.entry.icon_png.is_none());
    assert_eq!(
        crate::ui::color_icon_for(missing_row.entry.icon),
        Some(crate::ui::ColorIcon::Files)
    );
    assert!(rt.find("files-row-0").is_some());

    // Scrolling to a lower row requests the newly visible window lazily.
    rt.update(|s, tx| s.set_files_selection(30, tx));
    wait_for_file_icons(&mut rt, 41);
    let total_calls = calls.lock().unwrap_or_else(|e| e.into_inner()).len();
    assert!(total_calls > initial_calls);
    assert!(total_calls <= 41);
    let lower_path = scope.join("f39.bin");
    assert!(rt.state.files_icons.contains_key(&lower_path));
}

fn inline_root_scope(name: &str, files: &[&str]) -> PathBuf {
    let dir = files_fixture_dir(name);
    for rel in files {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create inline fixture parent");
        }
        std::fs::write(&path, "inline fixture").expect("write inline fixture");
    }
    dir
}

fn seed_inline_root_index(rt: &mut Runtime<PaletteView>, scope: &Path) {
    let settings = Settings {
        files_scopes: vec![scope.to_path_buf()],
        ..Settings::default()
    };
    rt.update(|s, _| {
        s.core.settings = settings.clone();
        let index = s.core.files_index().expect("file index service");
        assert!(!index.scan_sync(&settings, None).cancelled);
    });
    rt.frame(1.0 / 30.0);
}

fn type_root_query(rt: &mut Runtime<PaletteView>, query: &str) {
    if !query.is_empty() {
        rt.key(key(Key::Text(query.into()), Mods::default()));
    } else {
        rt.update(|s, tx| s.set_search_query(String::new(), tx));
    }
    rt.frame(1.0 / 30.0);
    assert_eq!(rt.state.query, query);
}

fn root_section_kinds(rt: &Runtime<PaletteView>) -> Vec<EntryKind> {
    rt.state.sections.iter().map(|section| section.kind).collect()
}

fn root_file_entries(rt: &Runtime<PaletteView>) -> Vec<Entry> {
    rt.state
        .sections
        .iter()
        .filter(|section| section.kind == EntryKind::File)
        .flat_map(|section| section.entries.iter().map(|ranked| ranked.entry.clone()))
        .collect()
}

fn wait_for_index_idle(rt: &Runtime<PaletteView>) {
    let index = rt.state.core.files_index().expect("file index service");
    let deadline = Instant::now() + Duration::from_secs(5);
    while index.is_indexing() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!index.is_indexing(), "background file scan did not finish");
}

#[test]
fn root_search_blends_top_five_inline_files_between_apps_and_web_fallback() {
    let (_guard, mut rt) = test_runtime();
    let scope = inline_root_scope(
        "root-blend",
        &[
            "report.txt",
            "report1.txt",
            "report2.txt",
            "report3.txt",
            "report4.txt",
            "report5.txt",
            "report6.txt",
        ],
    );
    seed_inline_root_index(&mut rt, &scope);
    type_root_query(&mut rt, "report");

    let kinds = root_section_kinds(&rt);
    let files_pos = kinds
        .iter()
        .position(|kind| *kind == EntryKind::File)
        .expect("Files section");
    let web_pos = kinds
        .iter()
        .position(|kind| *kind == EntryKind::QueryResult)
        .expect("web fallback section");
    assert!(files_pos < web_pos, "Files must sit above web search");
    assert!(kinds[..files_pos].iter().all(|kind| matches!(
        kind,
        EntryKind::Calculator | EntryKind::SystemAction | EntryKind::Command | EntryKind::Application
    )));
    assert_eq!(rt.state.sections[files_pos].title, "Files");

    let files = root_file_entries(&rt);
    let names: Vec<&str> = files.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "report.txt",
            "report1.txt",
            "report2.txt",
            "report3.txt",
            "report4.txt"
        ]
    );
    for entry in &files {
        assert_eq!(entry.kind, EntryKind::File);
        assert_eq!(entry.preference_key, entry.id);
        assert!(entry.is_query_driven());
        let EntryPayload::File { path, .. } = &entry.payload else {
            panic!("inline rows must carry EntryPayload::File");
        };
        assert!(path.starts_with(&scope));
        assert_eq!(entry.id, format!("file:{}", glob_path(path)));
    }
    assert!(rt.find("entry-row-0").is_some());
    assert!(rt.state.core.settings.aliases.is_empty());
    assert!(rt.state.core.settings.favorites.is_empty());
    assert!(rt.state.core.settings.disabled_entries.is_empty());
    assert!(rt.state.core.settings.entry_hotkeys.is_empty());
    assert!(rt.state.core.settings.frecency.visits.is_empty());
}

#[test]
fn root_search_inline_files_honor_toggle_and_empty_query() {
    let (_guard, mut rt) = test_runtime();
    let scope = inline_root_scope("root-toggle", &["report.txt", "report1.txt"]);
    seed_inline_root_index(&mut rt, &scope);
    type_root_query(&mut rt, "report");
    assert_eq!(root_file_entries(&rt).len(), 2);

    rt.update(|s, _| s.core.settings.files_inline_in_root = false);
    rt.update(|s, tx| s.apply_effects(vec![Effect::RefreshEntries], tx));
    rt.frame(1.0 / 30.0);
    assert!(root_file_entries(&rt).is_empty());
    assert!(root_section_kinds(&rt).contains(&EntryKind::QueryResult));

    rt.update(|s, _| s.core.settings.files_inline_in_root = true);
    type_root_query(&mut rt, "");
    assert!(!root_section_kinds(&rt).contains(&EntryKind::File));
    assert!(root_file_entries(&rt).is_empty());

    type_root_query(&mut rt, "report");
    assert_eq!(root_file_entries(&rt).len(), 2);
}

#[test]
fn root_search_inline_files_lazy_start_with_isolated_temp_scope() {
    let (_guard, mut rt) = test_runtime();
    let scope = inline_root_scope("root-lazy", &["alpha.txt"]);
    let settings = Settings {
        files_scopes: vec![scope.clone()],
        ..Settings::default()
    };
    rt.update(|s, _| s.core.settings = settings.clone());
    assert!(
        !rt.state
            .core
            .files_index()
            .expect("file index service")
            .started()
    );

    // Explicit isolated-scope seam (PER-86 pattern); headless root typing never
    // implicitly scans the developer's real $HOME.
    rt.update(|s, _| s.ensure_files_index_started_with(&settings));
    assert!(
        rt.state
            .core
            .files_index()
            .expect("file index service")
            .started()
    );
    wait_for_index_idle(&rt);

    rt.update(|s, tx| s.set_search_query("alpha".into(), tx));
    rt.frame(1.0 / 30.0);
    let files = root_file_entries(&rt);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name, "alpha.txt");
    assert!(matches!(
        &files[0].payload,
        EntryPayload::File { path, .. } if path == &scope.join("alpha.txt")
    ));
}

#[test]
fn root_search_failing_or_empty_index_adds_no_rows_without_breaking_typing() {
    let (_guard, mut rt) = test_runtime();
    let cache_path = crate::runtime::data_dir()
        .expect("test profile data dir")
        .join("files_index.json");
    std::fs::write(&cache_path, "{ not valid json").expect("write corrupt cache");
    let settings = Settings {
        files_scopes: Vec::new(),
        ..Settings::default()
    };
    rt.update(|s, _| s.core.settings = settings.clone());
    rt.update(|s, _| s.ensure_files_index_started_with(&settings));
    wait_for_index_idle(&rt);
    assert!(
        rt.state
            .core
            .files_index()
            .expect("file index service")
            .snapshot()
            .records
            .is_empty()
    );

    type_root_query(&mut rt, "xyz");
    assert_eq!(rt.state.query, "xyz");
    assert!(root_file_entries(&rt).is_empty());
    assert!(root_section_kinds(&rt).contains(&EntryKind::QueryResult));
    assert!(rt.find("entry-row-0").is_some());
}

#[test]
fn root_search_inline_file_ctrl_k_exposes_open_action_without_configure_actions() {
    let (_guard, mut rt) = test_runtime();
    let scope = inline_root_scope("root-actions", &["notes.txt"]);
    seed_inline_root_index(&mut rt, &scope);
    type_root_query(&mut rt, "notes");
    let files = root_file_entries(&rt);
    assert_eq!(files.len(), 1);
    let file_path = match &files[0].payload {
        EntryPayload::File { path, .. } => path.clone(),
        _ => panic!("inline row must carry EntryPayload::File"),
    };
    let selected = rt
        .state
        .flat_entries
        .iter()
        .position(|ranked| ranked.entry.id == files[0].id)
        .expect("inline file in flat entries");
    rt.update(|s, _| s.selected = selected);
    rt.key(ctrl('k'));
    rt.frame(1.0 / 30.0);

    let panel = rt.state.action_panel.as_ref().expect("action panel");
    assert_eq!(panel.current_level().title, "notes.txt");
    let actions = &panel.current_level().actions;
    assert_eq!(actions[0].title, "Open File");
    assert!(actions[0].primary);
    assert_eq!(actions[0].command, ActionCommand::OpenFile(file_path));
    assert!(actions.iter().all(|action| !matches!(
        action.title.as_str(),
        "Configure Command" | "Add to Favorites" | "Set Hotkey" | "Set Alias" | "Disable"
    )));
    assert!(rt.find("action-row-0").is_some());

    rt.key(key(Key::Enter, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(!rt.state.visible);
}

// ---------------------------------------------------------------------------
// PER-89: file actions, mutations, modals (temp fixtures + faked platform seams)

use crate::core::file_actions::{trash_label, validate_file_name};
use crate::platform::file_actions::{self, FileActionBackend};

#[derive(Default)]
struct FakeFileActions {
    calls: Arc<Mutex<Vec<String>>>,
    fail_recycle: std::sync::atomic::AtomicBool,
}

impl FakeFileActions {
    fn record(&self, call: String) {
        self.calls
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(call);
    }

    fn calls(&self) -> Vec<String> {
        self.calls
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    fn isolated_trash() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mestlauch-per89-trash-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create isolated trash");
        dir
    }
}

impl FileActionBackend for FakeFileActions {
    fn copy_file(&self, path: &Path) -> Result<(), String> {
        self.record(format!("copy_file:{}", path.display()));
        Ok(())
    }

    fn open_in_terminal(&self, dir: &Path) -> Result<(), String> {
        self.record(format!("open_in_terminal:{}", dir.display()));
        if dir.is_dir() {
            Ok(())
        } else {
            Err("Open in Terminal is available for folders only".to_string())
        }
    }

    fn run_as_admin(&self, path: &Path) -> Result<(), String> {
        self.record(format!("run_as_admin:{}", path.display()));
        Ok(())
    }

    fn rename_file(&self, path: &Path, new_name: &str) -> Result<PathBuf, String> {
        self.record(format!("rename_file:{} -> {new_name}", path.display()));
        validate_file_name(new_name, false)?;
        let target = path
            .parent()
            .ok_or_else(|| "no parent".to_string())?
            .join(new_name);
        if &target != path && target.exists() {
            return Err(format!("'{new_name}' already exists"));
        }
        std::fs::rename(path, &target).map_err(|error| error.to_string())?;
        Ok(target)
    }

    fn recycle_path(&self, path: &Path) -> Result<(), String> {
        self.record(format!("recycle_path:{}", path.display()));
        if self.fail_recycle.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("could not move to Trash".to_string());
        }
        let name = path
            .file_name()
            .ok_or_else(|| "no file name".to_string())?;
        let mut target = Self::isolated_trash().join(name);
        for attempt in 2..1000 {
            if !target.exists() {
                break;
            }
            target = Self::isolated_trash().join(format!("{} ({attempt})", name.to_string_lossy()));
        }
        std::fs::rename(path, &target).map_err(|error| error.to_string())
    }

    fn duplicate_file(&self, path: &Path) -> Result<PathBuf, String> {
        let is_dir = path.is_dir();
        let target = duplicate_target(path, is_dir);
        self.record(format!(
            "duplicate_file:{} -> {}",
            path.display(),
            target.display()
        ));
        if is_dir {
            std::fs::create_dir_all(&target).map_err(|error| error.to_string())?;
            for entry in std::fs::read_dir(path).map_err(|error| error.to_string())? {
                let entry = entry.map_err(|error| error.to_string())?;
                std::fs::copy(entry.path(), target.join(entry.file_name()))
                    .map_err(|error| error.to_string())?;
            }
        } else {
            std::fs::copy(path, &target).map_err(|error| error.to_string())?;
        }
        Ok(target)
    }

    fn preview_file(&self, path: &Path) -> Result<(), String> {
        self.record(format!("preview_file:{}", path.display()));
        Ok(())
    }
}

struct FakeFileActionsGuard;

impl Drop for FakeFileActionsGuard {
    fn drop(&mut self) {
        file_actions::clear_file_action_backend_for_tests();
    }
}

fn install_fake_file_actions(fake: Arc<FakeFileActions>) -> FakeFileActionsGuard {
    file_actions::set_file_action_backend_for_tests(fake);
    FakeFileActionsGuard
}

fn wait_until(rt: &mut Runtime<PaletteView>, cond: impl Fn(&PaletteView) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !cond(&rt.state) && Instant::now() < deadline {
        rt.frame(1.0 / 30.0);
        std::thread::sleep(Duration::from_millis(5));
    }
    rt.frame(1.0 / 30.0);
    assert!(cond(&rt.state), "timed out waiting for file mutation");
}

fn seed_files_view_with_real_files(
    rt: &mut Runtime<PaletteView>,
    scope: &Path,
    rel_paths: &[(&str, bool)],
) -> Vec<PathBuf> {
    let records: Vec<FileRecord> = rel_paths
        .iter()
        .map(|(rel, is_dir)| test_file_record(scope.join(rel), *is_dir))
        .collect();
    let paths: Vec<PathBuf> = records.iter().map(|record| record.path.clone()).collect();
    seed_files_snapshot(rt, scope, records, paths.clone());
    open_files_via_command(rt);
    paths
}

fn open_file_modal(rt: &mut Runtime<PaletteView>, action: ActionCommand) {
    rt.update(|s, tx| s.execute_action(action, tx));
    rt.frame(1.0 / 30.0);
}

#[test]
fn files_action_panel_exposes_full_set_with_contextual_actions() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("per89-actions");
    std::fs::write(scope.join("report.txt"), "data").expect("write fixture");
    std::fs::create_dir_all(scope.join("Reports")).expect("mkdir fixture");
    let exe = scope.join("tool.sh");
    std::fs::write(&exe, "#!/bin/sh\n").expect("write executable fixture");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755))
            .expect("chmod fixture");
    }
    let paths = seed_files_view_with_real_files(
        &mut rt,
        &scope,
        &[("report.txt", false), ("Reports", true), ("tool.sh", false)],
    );
    let titles = |rt: &Runtime<PaletteView>| -> Vec<String> {
        rt.state
            .action_panel
            .as_ref()
            .expect("action panel")
            .current_level()
            .actions
            .iter()
            .map(|action| action.title.clone())
            .collect()
    };

    rt.key(ctrl('k'));
    rt.frame(1.0 / 30.0);
    let file_titles = titles(&rt);
    for expected in [
        "Open File",
        "Open File Location",
        "Copy Path",
        "Copy File",
        "Rename…",
        "Save as Duplicate",
        "Preview",
        "Exclude from Index",
        "Index Files",
        "Stop Indexing",
    ] {
        assert!(file_titles.contains(&expected.to_string()), "missing {expected}");
    }
    assert!(file_titles.contains(&format!("Move to {}", trash_label())));
    assert!(!file_titles.contains(&"Open in Terminal".to_string()));
    assert!(!file_titles.contains(&"Run as Admin".to_string()));
    let panel = rt.state.action_panel.as_ref().expect("action panel");
    let recycle = panel
        .current_level()
        .actions
        .iter()
        .find(|action| action.title.starts_with("Move to "))
        .expect("recycle action");
    assert!(recycle.dangerous);
    assert_eq!(recycle.command, ActionCommand::RecyclePath(paths[0].clone()));

    rt.key(key(Key::Escape, Mods::default()));
    rt.frame(1.0 / 30.0);
    rt.update(|s, tx| s.set_files_selection(1, tx));
    rt.key(ctrl('k'));
    rt.frame(1.0 / 30.0);
    let folder_titles = titles(&rt);
    assert!(folder_titles.contains(&"Open in Terminal".to_string()));
    assert!(!folder_titles.contains(&"Run as Admin".to_string()));

    rt.key(key(Key::Escape, Mods::default()));
    rt.frame(1.0 / 30.0);
    rt.update(|s, tx| s.set_files_selection(2, tx));
    rt.key(ctrl('k'));
    rt.frame(1.0 / 30.0);
    let exe_titles = titles(&rt);
    assert!(exe_titles.contains(&"Run as Admin".to_string()));
    assert!(!exe_titles.contains(&"Open in Terminal".to_string()));
}

#[test]
fn rename_modal_validates_inline_cancels_and_confirms_in_place() {
    let (_guard, mut rt) = test_runtime();
    let fake = Arc::new(FakeFileActions::default());
    let _seam = install_fake_file_actions(fake.clone());
    let scope = files_fixture_dir("per89-rename");
    std::fs::write(scope.join("old.txt"), "original").expect("write fixture");
    std::fs::write(scope.join("taken.txt"), "taken").expect("write fixture");
    let old = scope.join("old.txt");
    let taken = scope.join("taken.txt");
    let _paths = seed_files_view_with_real_files(
        &mut rt,
        &scope,
        &[("old.txt", false), ("taken.txt", false)],
    );

    open_file_modal(
        &mut rt,
        ActionCommand::RenameFile {
            path: old.clone(),
            new_name: String::new(),
        },
    );
    assert!(matches!(
        rt.state.modal,
        Some(super::ModalState::FileRename { .. })
    ));
    assert!(rt.find("file-rename-input").is_some());
    assert_eq!(rt.state.file_rename_input.text, "old.txt");
    rt.key(key(Key::Text("2".into()), Mods::default()));
    rt.frame(1.0 / 30.0);
    assert_eq!(rt.state.file_rename_input.text, "old.txt2");

    for (input, expected) in [
        ("", "empty"),
        ("a/b.txt", "cannot contain"),
        ("trailing.", "dot or space"),
        ("trailing ", "dot or space"),
        ("taken.txt", "already exists"),
    ] {
        rt.update(|s, _| s.file_rename_input.replace_text(input));
        rt.key(key(Key::Enter, Mods::default()));
        rt.frame(1.0 / 30.0);
        assert!(matches!(
            &rt.state.modal,
            Some(super::ModalState::FileRename { error: Some(error), .. })
            if error.contains(expected)
        ), "expected inline error for {input:?}");
        assert!(old.exists(), "invalid input must not touch disk");
    }
    assert!(fake.calls().is_empty(), "no platform rename before valid input");

    rt.key(key(Key::Escape, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(rt.state.modal.is_none());
    assert!(old.exists());

    open_file_modal(
        &mut rt,
        ActionCommand::RenameFile {
            path: old.clone(),
            new_name: String::new(),
        },
    );
    rt.update(|s, _| s.file_rename_input.replace_text("new.txt"));
    rt.key(key(Key::Enter, Mods::default()));
    wait_until(&mut rt, |s| !old.exists() && s.files_rows[0].entry.name == "new.txt");
    let new = scope.join("new.txt");
    assert!(new.exists());
    assert_eq!(std::fs::read_to_string(&new).ok().as_deref(), Some("original"));
    assert!(taken.exists());
    assert_eq!(rt.state.files_rows.get(rt.state.files_selected).map(|row| row.path.clone()), Some(new.clone()));
    assert_eq!(rt.state.files_detail.as_ref().map(|detail| detail.name.as_str()), Some("new.txt"));
    assert_eq!(fake.calls(), vec!["rename_file:{} -> new.txt".replace("{}", &old.display().to_string())]);
}

#[test]
fn recycle_confirm_modal_cancel_failure_and_success() {
    let (_guard, mut rt) = test_runtime();
    let fake = Arc::new(FakeFileActions::default());
    let _seam = install_fake_file_actions(fake.clone());
    let scope = files_fixture_dir("per89-recycle");
    std::fs::write(scope.join("a.txt"), "a").expect("write a");
    std::fs::write(scope.join("b.txt"), "b").expect("write b");
    let a = scope.join("a.txt");
    let b = scope.join("b.txt");
    let paths = seed_files_view_with_real_files(
        &mut rt,
        &scope,
        &[("a.txt", false), ("b.txt", false)],
    );

    open_file_modal(&mut rt, ActionCommand::RecyclePath(a.clone()));
    assert!(matches!(
        &rt.state.modal,
        Some(super::ModalState::RecycleConfirm { title, .. }) if title == "a.txt"
    ));
    let texts = rendered_texts(&mut rt);
    assert!(texts.iter().any(|text| text.contains("a.txt")));
    assert!(texts.iter().any(|text| text.contains("Trash")));

    rt.key(key(Key::Escape, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(rt.state.modal.is_none());
    assert!(a.exists());
    assert!(fake.calls().is_empty());

    // Failure keeps the row and selection and shows an error toast.
    fake.fail_recycle.store(true, std::sync::atomic::Ordering::SeqCst);
    open_file_modal(&mut rt, ActionCommand::RecyclePath(a.clone()));
    rt.key(key(Key::Enter, Mods::default()));
    wait_until(&mut rt, |s| s.toast.is_some());
    assert!(a.exists());
    assert_eq!(rt.state.files_rows.len(), 2);
    assert_eq!(rt.state.files_rows.get(rt.state.files_selected).map(|row| row.path.clone()), Some(a.clone()));
    assert!(rt.state.toast.as_ref().is_some_and(|(message, _)| message.contains("could not move to Trash")));

    // Success moves recoverably and drops selection to the neighbor.
    fake.fail_recycle.store(false, std::sync::atomic::Ordering::SeqCst);
    open_file_modal(&mut rt, ActionCommand::RecyclePath(a.clone()));
    rt.key(key(Key::Enter, Mods::default()));
    wait_until(&mut rt, |s| s.files_rows.len() == 1);
    assert!(!a.exists());
    assert!(FakeFileActions::isolated_trash().join("a.txt").exists());
    assert_eq!(rt.state.files_rows[0].path, b);
    assert_eq!(rt.state.files_selected, 0);
    assert_eq!(fake.calls().iter().filter(|call| call.starts_with("recycle_path:")).count(), 2);
    assert_eq!(paths.len(), 2);
}

#[test]
fn duplicate_creates_collision_safe_sibling_and_updates_rows() {
    let (_guard, mut rt) = test_runtime();
    let _seam = install_fake_file_actions(Arc::new(FakeFileActions::default()));
    let scope = files_fixture_dir("per89-duplicate");
    std::fs::write(scope.join("notes.txt"), "content").expect("write fixture");
    std::fs::write(scope.join("notes (copy).txt"), "copy 1").expect("write copy 1");
    std::fs::write(scope.join("notes (2).txt"), "copy 2").expect("write copy 2");
    let source = scope.join("notes.txt");
    let expected = scope.join("notes (3).txt");
    seed_files_view_with_real_files(
        &mut rt,
        &scope,
        &[("notes.txt", false)],
    );
    rt.key(key(Key::Text("notes".into()), Mods::default()));
    rt.frame(1.0 / 30.0);
    assert_eq!(rt.state.files_rows.len(), 1);

    rt.update(|s, tx| {
        let effects = s.core.execute(&ActionCommand::DuplicateFile(source.clone()), "", now_secs());
        s.apply_effects(effects, tx);
    });
    wait_until(&mut rt, |s| {
        expected.exists() && s.files_rows.iter().any(|row| row.path == expected)
    });
    assert_eq!(std::fs::read_to_string(&expected).ok().as_deref(), Some("content"));
    assert!(rt
        .state
        .files_rows
        .iter()
        .any(|row| row.path == expected));
    assert!(rt
        .state
        .toast
        .as_ref()
        .is_some_and(|(message, _)| message.contains("notes (3).txt")));
}

#[test]
fn exclude_from_index_updates_settings_and_filters_rows() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("per89-exclude");
    std::fs::write(scope.join("skip.log"), "log").expect("write log");
    std::fs::write(scope.join("keep.txt"), "keep").expect("write keep");
    let skip = scope.join("skip.log");
    seed_files_view_with_real_files(
        &mut rt,
        &scope,
        &[("skip.log", false), ("keep.txt", false)],
    );
    rt.key(key(Key::Text("e".into()), Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(rt.state.files_rows.iter().any(|row| row.path == skip));

    rt.update(|s, tx| {
        let effects = s.core.execute(&ActionCommand::ExcludeFromIndex(skip.clone()), "", now_secs());
        s.apply_effects(effects, tx);
    });
    wait_for_index_idle(&rt);
    rt.frame(1.0 / 30.0);
    assert_eq!(
        rt.state.core.settings.files_ignore_patterns,
        vec!["skip.log".to_string()]
    );
    assert!(!rt.state.files_rows.iter().any(|row| row.path == skip));
    assert!(rt.state.files_rows.iter().any(|row| row.path == scope.join("keep.txt")));
    rt.update(|s, _| s.refresh_results());
    assert!(root_file_entries(&rt).iter().all(|entry| match &entry.payload {
        EntryPayload::File { path, .. } => path != &skip,
        _ => true,
    }));
}

#[test]
fn file_actions_delegate_to_platform_seams() {
    let (_guard, mut rt) = test_runtime();
    let fake = Arc::new(FakeFileActions::default());
    let _seam = install_fake_file_actions(fake.clone());
    let scope = files_fixture_dir("per89-delegate");
    std::fs::write(scope.join("file.txt"), "data").expect("write file");
    std::fs::create_dir_all(scope.join("folder")).expect("mkdir folder");
    let file = scope.join("file.txt");
    let folder = scope.join("folder");
    seed_files_view_with_real_files(
        &mut rt,
        &scope,
        &[("file.txt", false), ("folder", true)],
    );

    for action in [
        ActionCommand::CopyFile(file.clone()),
        ActionCommand::OpenInTerminal(folder.clone()),
        ActionCommand::OpenInTerminal(file.clone()),
        ActionCommand::RunAsAdmin(file.clone()),
        ActionCommand::PreviewFile(file.clone()),
        ActionCommand::CopyText(file.display().to_string()),
        ActionCommand::RevealPath(folder.clone()),
    ] {
        rt.update(|s, tx| {
            let effects = s.core.execute(&action, "", now_secs());
            s.apply_effects(effects, tx);
        });
        rt.frame(1.0 / 30.0);
    }

    assert_eq!(
        fake.calls(),
        vec![
            format!("copy_file:{}", file.display()),
            format!("open_in_terminal:{}", folder.display()),
            format!("open_in_terminal:{}", file.display()),
            format!("run_as_admin:{}", file.display()),
            format!("preview_file:{}", file.display()),
        ]
    );
    assert!(rt
        .state
        .toast
        .as_ref()
        .is_some_and(|(message, _)| message.contains("Opened in")));
    // The non-folder terminal call failed and toasted, leaving state unchanged.
    assert_eq!(rt.state.files_rows.len(), 2);
}

#[test]
fn files_view_large_index_search_updates_rows_without_blocking_the_key_handler() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("async-view");
    let records: Vec<FileRecord> = (0..2_000)
        .map(|index| test_file_record(scope.join(format!("needle-{index:04}.txt")), false))
        .collect();
    seed_files_snapshot(&mut rt, &scope, records, Vec::new());
    open_files_via_command(&mut rt);

    let started = Instant::now();
    rt.key(key(Key::Text("needle".into()), Mods::default()));
    rt.frame(1.0 / 30.0);
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_millis(500),
        "typing into the file search blocked for {elapsed:?}"
    );
    wait_until(&mut rt, |s| s.files_rows.len() == 50);
    assert!(rt
        .state
        .files_rows
        .iter()
        .all(|row| row.entry.name.starts_with("needle-")));
    assert_eq!(rt.state.files_detail.as_ref().map(|d| d.name.as_str()), Some("needle-0000.txt"));
}

#[test]
fn files_view_keeps_rows_and_detail_painted_while_new_query_searches() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("no-flicker");
    let records: Vec<FileRecord> = (0..2_000)
        .map(|index| test_file_record(scope.join(format!("needle-{index:04}.txt")), false))
        .collect();
    seed_files_snapshot(&mut rt, &scope, records, Vec::new());
    open_files_via_command(&mut rt);
    rt.key(key(Key::Text("needle".into()), Mods::default()));
    rt.frame(1.0 / 30.0);
    wait_until(&mut rt, |s| s.files_rows.len() == 50);
    let before: Vec<String> = rt
        .state
        .files_rows
        .iter()
        .map(|row| row.entry.name.clone())
        .collect();
    let detail_before = rt
        .state
        .files_detail
        .as_ref()
        .map(|detail| detail.name.clone());

    rt.update(|s, _| s.set_files_query("needle-0001".into()));
    assert_eq!(
        rt.state
            .files_rows
            .iter()
            .map(|row| row.entry.name.clone())
            .collect::<Vec<_>>(),
        before,
        "old rows must remain painted until the replacement results arrive"
    );
    assert_eq!(
        rt.state
            .files_detail
            .as_ref()
            .map(|detail| detail.name.clone()),
        detail_before,
        "detail pane must not flash empty while searching"
    );

    wait_until(&mut rt, |s| {
        s.files_rows
            .first()
            .is_some_and(|row| row.entry.name != before[0])
    });
}

#[test]
fn root_search_large_inline_index_updates_files_asynchronously() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("async-root");
    let records: Vec<FileRecord> = (0..2_000)
        .map(|index| test_file_record(scope.join(format!("needle-{index:04}.txt")), false))
        .collect();
    seed_files_snapshot(&mut rt, &scope, records, Vec::new());

    let started = Instant::now();
    rt.update(|s, tx| s.set_search_query("needle".into(), tx));
    rt.frame(1.0 / 30.0);
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_millis(500),
        "typing into root search blocked for {elapsed:?}"
    );
    wait_until(&mut rt, |s| {
        s.sections.iter().any(|section| {
            section.kind == EntryKind::File && !section.entries.is_empty()
        })
    });
    let entries = rt
        .state
        .sections
        .iter()
        .filter(|section| section.kind == EntryKind::File)
        .flat_map(|section| section.entries.iter().map(|ranked| ranked.entry.name.clone()))
        .collect::<Vec<_>>();
    assert_eq!(entries.len(), 5);
    assert_eq!(entries[0], "needle-0000.txt");

    // Narrowing the root query keeps the Files section populated from the
    // small previous result set while the background search catches up.
    rt.update(|s, tx| s.set_search_query("needle-0000".into(), tx));
    let narrowed = rt
        .state
        .sections
        .iter()
        .filter(|section| section.kind == EntryKind::File)
        .flat_map(|section| section.entries.iter().map(|ranked| ranked.entry.name.clone()))
        .collect::<Vec<_>>();
    assert!(
        !narrowed.is_empty(),
        "Files section must not blink out while narrowing a root query"
    );
}

#[test]
fn file_and_entry_icon_caches_stay_bounded() {
    let (_guard, mut rt) = test_runtime();
    let png = Arc::new(test_icon_png());
    {
        let mut state = rt
            .state
            .files_icon_state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        for index in 0..(super::FILE_ICON_CACHE_LIMIT + 80) {
            state.completed.push((
                PathBuf::from(format!("/tmp/mestlauch-cache-icon-{index}.png")),
                Some(Arc::clone(&png)),
            ));
        }
        for index in 0..(super::FILE_ICON_FAILED_LIMIT + 80) {
            state.completed.push((
                PathBuf::from(format!("/tmp/mestlauch-missing-icon-{index}.png")),
                None,
            ));
        }
    }
    rt.update(|s, _| {
        assert!(s.drain_file_icon_results());
    });
    assert_eq!(rt.state.files_icons.len(), super::FILE_ICON_CACHE_LIMIT);
    assert_eq!(
        rt.state.files_icon_failed.len(),
        super::FILE_ICON_FAILED_LIMIT
    );

    let png_bytes = test_icon_png();
    let entries: Vec<Entry> = (0..(super::ENTRY_ICON_CACHE_LIMIT + 80))
        .map(|index| {
            let mut entry = Entry::new(
                format!("cache-test-entry-{index}"),
                format!("Cache Test {index}"),
                EntryKind::File,
                crate::core::Icon::FileText,
                EntryPayload::Command {
                    command_id: "cache-test".into(),
                },
            );
            entry.icon_png = Some(Arc::new(png_bytes.clone()));
            entry
        })
        .collect();
    rt.update(|s, _| s.cache_entry_icons(&entries));
    assert_eq!(rt.state.entry_icons.len(), super::ENTRY_ICON_CACHE_LIMIT);
}

#[test]
fn application_icons_load_lazily_in_background_and_stay_bounded() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let mut rt = test_runtime_sized_locked((860.0, 600.0));
    let calls = Arc::new(Mutex::new(Vec::<PathBuf>::new()));
    let calls_for_seam = calls.clone();
    let png = test_icon_png();
    crate::platform::set_app_icon_extractor_for_tests(Arc::new(move |path: &Path| {
        if !path
            .to_string_lossy()
            .starts_with("/tmp/mestlauch-lazy-app-")
        {
            return None;
        }
        calls_for_seam
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(path.to_path_buf());
        Some(png.clone())
    }));
    let _seam = AppIconSeamGuard;

    let entries: Vec<Entry> = (0..(super::ENTRY_ICON_CACHE_LIMIT + 16))
        .map(|index| {
            Entry::new(
                format!("test-lazy-app-{index}"),
                format!("Test Lazy App {index}"),
                EntryKind::Application,
                crate::core::Icon::App,
                EntryPayload::Application {
                    path: PathBuf::from(format!("/tmp/mestlauch-lazy-app-{index}.desktop")),
                },
            )
        })
        .collect();
    assert!(entries.iter().all(|entry| entry.icon_png.is_none()));
    rt.update(|s, _| s.cache_entry_icons(&entries));
    // Extraction happens on the worker thread; no pixel is attached synchronously.
    assert!(!rt.state.entry_icons.contains_key("test-lazy-app-0"));

    let deadline = Instant::now() + Duration::from_secs(3);
    while calls.lock().unwrap_or_else(|error| error.into_inner()).len()
        < super::ENTRY_ICON_CACHE_LIMIT
        && Instant::now() < deadline
    {
        rt.frame(1.0 / 30.0);
        std::thread::sleep(Duration::from_millis(5));
    }
    rt.frame(1.0 / 30.0);
    let calls = calls.lock().unwrap_or_else(|error| error.into_inner()).clone();
    assert_eq!(
        calls.len(),
        super::ENTRY_ICON_CACHE_LIMIT,
        "only a bounded icon set is requested for a large app list"
    );
    assert!(rt.state.entry_icons.contains_key("test-lazy-app-0"));
    assert!(rt.state.entry_icons.len() <= super::ENTRY_ICON_CACHE_LIMIT);
}

#[test]
fn agent_mode_dry_run_leaves_real_files_untouched() {
    let (_guard, _rt) = test_runtime();
    // Do not install a test backend: use the real SystemFileActions with the
    // test profile's agent mode enabled.
    assert!(crate::runtime::is_agent());
    let scope = files_fixture_dir("per89-agent");
    std::fs::write(scope.join("report.txt"), "original").expect("write report");
    std::fs::create_dir_all(scope.join("folder")).expect("mkdir folder");
    std::fs::write(scope.join("folder/child.txt"), "child").expect("write child");
    let report = scope.join("report.txt");
    let folder = scope.join("folder");
    let actions = file_actions::system_file_actions();

    assert!(actions.copy_file(&report).is_ok());
    assert!(actions.open_in_terminal(&folder).is_ok());
    assert!(actions.run_as_admin(&report).is_ok());
    assert!(actions.rename_file(&report, "renamed.txt").is_ok());
    assert!(actions.recycle_path(&report).is_ok());
    assert!(actions.duplicate_file(&report).is_ok());
    assert!(actions.preview_file(&report).is_ok());

    assert_eq!(std::fs::read_to_string(&report).ok().as_deref(), Some("original"));
    assert!(folder.join("child.txt").exists());
    assert!(!scope.join("renamed.txt").exists());
    assert!(!scope.join("report (copy).txt").exists());
    assert_eq!(
        std::fs::read_dir(&scope)
            .expect("read scope")
            .count(),
        2
    );
}

// ---------------------------------------------------------------------------
// PER-91: Settings → Files

use crate::core::settings::default_files_scopes;
use crate::platform::folder_picker::{self, FolderPickerBackend};

#[derive(Default)]
struct FakeFolderPicker {
    path: Arc<Mutex<Option<PathBuf>>>,
    calls: Arc<Mutex<usize>>,
}

impl FolderPickerBackend for FakeFolderPicker {
    fn pick_folder(&self) -> Result<Option<PathBuf>, String> {
        *self
            .calls
            .lock()
            .unwrap_or_else(|error| error.into_inner()) += 1;
        Ok(self
            .path
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone())
    }
}

struct FakeFolderPickerGuard;

impl Drop for FakeFolderPickerGuard {
    fn drop(&mut self) {
        folder_picker::clear_folder_picker_backend_for_tests();
    }
}

fn install_fake_folder_picker(path: Option<PathBuf>) -> (Arc<FakeFolderPicker>, FakeFolderPickerGuard) {
    let fake = Arc::new(FakeFolderPicker {
        path: Arc::new(Mutex::new(path)),
        calls: Arc::new(Mutex::new(0)),
    });
    folder_picker::set_folder_picker_backend_for_tests(fake.clone());
    (fake, FakeFolderPickerGuard)
}

fn open_files_settings(rt: &mut Runtime<PaletteView>) {
    open_settings_window(rt);
    rt.with_window("settings", |settings_rt| {
        settings_rt.frame(1.0 / 30.0);
        let (x, y) = settings_rt
            .find("settings-tab-4")
            .expect("Files tab sidebar row");
        settings_rt.pointer_down(x, y);
        settings_rt.pointer_up(x, y);
        settings_rt.frame(1.0 / 30.0);
        assert_eq!(settings_rt.state.settings_tab, SettingsTab::Files);
    })
    .unwrap();
    rt.frame(1.0 / 30.0);
}

fn click_settings_key(rt: &mut Runtime<PaletteView>, key: &str) {
    rt.with_window("settings", |settings_rt| {
        for _ in 0..4 {
            settings_rt.frame(1.0 / 30.0);
            let Some((x, y)) = settings_rt.find(key) else {
                panic!("missing settings control {key}");
            };
            if y < 520.0 {
                settings_rt.pointer_down(x, y);
                settings_rt.pointer_up(x, y);
                settings_rt.frame(1.0 / 30.0);
                return;
            }
            settings_rt.wheel(500.0, 400.0, -240.0);
            settings_rt.frame(1.0 / 30.0);
        }
        let (x, y) = settings_rt.find(key).expect("settings control after scroll");
        settings_rt.pointer_down(x, y);
        settings_rt.pointer_up(x, y);
        settings_rt.frame(1.0 / 30.0);
    })
    .unwrap();
    rt.frame(1.0 / 30.0);
}

fn settings_files_texts(rt: &mut Runtime<PaletteView>) -> Vec<String> {
    rt.with_window("settings", |settings_rt| {
        settings_rt.frame(0.0);
        rendered_texts(settings_rt)
    })
    .unwrap()
}

#[test]
fn settings_files_tab_renders_all_sections_and_controls() {
    let (_guard, mut rt) = test_runtime();
    open_files_settings(&mut rt);

    let keys = [
        "settings-files",
        "files-scope-add",
        "files-index-status",
        "files-index-now",
        "files-index-stop",
        "files-include-hidden",
        "files-ignore-code-files",
        "files-ignore-sdk-folders",
        "files-ignore-patterns-input",
        "files-ignore-patterns-apply",
        "files-reset",
        "files-inline-in-root",
        "files-max-results-input",
        "files-max-results-apply",
    ];
    rt.with_window("settings", |settings_rt| {
        settings_rt.frame(0.0);
        for key in keys {
            assert!(settings_rt.find(key).is_some(), "missing {key}");
        }
    })
    .unwrap();

    let texts = settings_files_texts(&mut rt);
    for heading in [
        "Search scopes",
        "Index",
        "Filters",
        "Root Search",
        "Include Hidden Files",
        "Ignore Code & Data Files",
        "Ignore SDK Folders",
        "Ignore patterns",
        "Reset to Defaults",
        "Include Files in Root Search",
        "Max results",
        "Add folder…",
        "Index Files",
        "Stop Indexing",
    ] {
        assert!(
            texts.iter().any(|text| text.contains(heading)),
            "missing text {heading}"
        );
    }
}

#[test]
fn settings_files_scopes_add_remove_persists_across_reload() {
    let (_guard, mut rt) = test_runtime();
    let first = files_fixture_dir("per91-scope-first");
    let second = files_fixture_dir("per91-scope-second");
    let (fake, _seam) = install_fake_folder_picker(Some(first.clone()));

    rt.update(|s, tx| {
        s.core.settings.files_scopes.clear();
        s.sync_files_settings_inputs();
        s.apply_files_settings(tx);
    });
    open_files_settings(&mut rt);
    rt.with_window("settings", |settings_rt| {
        settings_rt.frame(0.0);
        assert!(settings_rt.find("files-scopes-empty").is_some());
    })
    .unwrap();

    click_settings_key(&mut rt, "files-scope-add");
    assert_eq!(rt.state.core.settings.files_scopes, vec![first.clone()]);
    assert_eq!(
        crate::storage::load_settings().files_scopes,
        vec![first.clone()]
    );
    rt.with_window("settings", |settings_rt| {
        settings_rt.frame(0.0);
        assert!(settings_rt.find("files-scope-row-0").is_some());
    })
    .unwrap();

    // Adding the same folder twice does not duplicate it.
    click_settings_key(&mut rt, "files-scope-add");
    assert_eq!(rt.state.core.settings.files_scopes, vec![first.clone()]);

    *fake.path.lock().unwrap_or_else(|e| e.into_inner()) = Some(second.clone());
    click_settings_key(&mut rt, "files-scope-add");
    assert_eq!(
        rt.state.core.settings.files_scopes,
        vec![first.clone(), second.clone()]
    );
    assert_eq!(*fake.calls.lock().unwrap_or_else(|e| e.into_inner()), 3);

    click_settings_key(&mut rt, "files-scope-remove-0");
    assert_eq!(rt.state.core.settings.files_scopes, vec![second.clone()]);
    assert_eq!(
        crate::app::AppCore::new().settings.files_scopes,
        vec![second.clone()]
    );

    click_settings_key(&mut rt, "files-scope-remove-0");
    assert!(rt.state.core.settings.files_scopes.is_empty());
    assert!(crate::storage::load_settings().files_scopes.is_empty());
    rt.with_window("settings", |settings_rt| {
        settings_rt.frame(0.0);
        assert!(settings_rt.find("files-scopes-empty").is_some());
    })
    .unwrap();
}

#[test]
fn settings_files_explicit_empty_scopes_persist_and_show_prompting_empty_state() {
    assert!(!default_files_scopes().is_empty(), "default scope is home");
    let (_guard, mut rt) = test_runtime();
    open_files_settings(&mut rt);

    click_settings_key(&mut rt, "files-scope-remove-0");
    assert!(rt.state.core.settings.files_scopes.is_empty());
    assert!(crate::storage::load_settings().files_scopes.is_empty());
    assert!(crate::app::AppCore::new().settings.files_scopes.is_empty());

    let texts = settings_files_texts(&mut rt);
    assert!(texts.iter().any(|text| text.contains("No search scopes")));
    assert!(texts.iter().any(|text| text.contains("Add a folder")));

    // A freshly constructed palette view loads the explicit empty vec, not the home default.
    let reloaded = crate::storage::load_settings();
    assert!(reloaded.files_scopes.is_empty());
}

#[test]
fn settings_files_offline_scope_shows_indicator() {
    let (_guard, mut rt) = test_runtime();
    let missing = files_fixture_dir("per91-offline");
    std::fs::remove_dir_all(&missing).expect("remove scope to simulate disconnect");
    open_files_settings(&mut rt);

    rt.update(|s, tx| {
        s.core.settings.files_scopes = vec![missing.clone()];
        s.apply_files_settings(tx);
    });
    rt.frame(1.0 / 30.0);
    let index = rt.state.core.files_index().expect("file index service");
    assert!(index.status().offline_scopes.contains(&missing));
    let texts = settings_files_texts(&mut rt);
    assert!(texts.iter().any(|text| text.contains("Offline")));
    assert!(texts.iter().any(|text| text.contains("Disconnected")));
}

#[test]
fn settings_files_toggles_apply_live_to_index_and_root_search() {
    let (_guard, mut rt) = test_runtime();
    let scope = inline_root_scope(
        "per91-live",
        &[
            "visible.txt",
            ".hidden.txt",
            "alpha.txt",
            "main.ts",
            "package.json",
            "cache.db",
            "photo.png",
        ],
    );
    let settings = Settings {
        files_scopes: vec![scope.clone()],
        ..Settings::default()
    };
    rt.update(|s, _| {
        s.core.settings = settings.clone();
        let index = s.core.files_index().expect("file index service");
        index.ensure_started(&settings);
    });
    wait_for_index_idle(&rt);
    let has_path = |rt: &Runtime<PaletteView>, name: &str| -> bool {
        rt.state
            .core
            .files_index()
            .expect("file index service")
            .snapshot()
            .records
            .iter()
            .any(|record| record.path == scope.join(name))
    };
    assert!(has_path(&rt, "visible.txt"));
    assert!(!has_path(&rt, ".hidden.txt"));
    open_files_settings(&mut rt);

    click_settings_key(&mut rt, "files-include-hidden");
    assert!(rt.state.core.settings.files_include_hidden);
    assert!(rt.state.core.files_index().expect("index").config().include_hidden);
    wait_for_index_idle(&rt);
    assert!(has_path(&rt, ".hidden.txt"));
    assert_eq!(
        crate::storage::load_settings().files_include_hidden,
        true
    );

    click_settings_key(&mut rt, "files-include-hidden");
    assert!(!rt.state.core.settings.files_include_hidden);
    wait_for_index_idle(&rt);
    assert!(!has_path(&rt, ".hidden.txt"));

    assert!(has_path(&rt, "main.ts"));
    assert!(has_path(&rt, "package.json"));
    assert!(has_path(&rt, "cache.db"));
    click_settings_key(&mut rt, "files-ignore-code-files");
    assert!(rt.state.core.settings.files_ignore_code_files);
    assert!(rt.state.core.files_index().expect("index").config().ignore_code_files);
    wait_for_index_idle(&rt);
    assert!(!has_path(&rt, "main.ts"));
    assert!(!has_path(&rt, "package.json"));
    assert!(!has_path(&rt, "cache.db"));
    assert!(has_path(&rt, "photo.png"));
    assert!(has_path(&rt, "visible.txt"));
    assert_eq!(
        crate::storage::load_settings().files_ignore_code_files,
        true
    );

    click_settings_key(&mut rt, "files-ignore-code-files");
    assert!(!rt.state.core.settings.files_ignore_code_files);
    wait_for_index_idle(&rt);
    assert!(has_path(&rt, "main.ts"));
    assert!(has_path(&rt, "package.json"));
    assert_eq!(
        crate::storage::load_settings().files_ignore_code_files,
        false
    );

    type_root_query(&mut rt, "visible");
    assert_eq!(root_file_entries(&rt).len(), 1);
    click_settings_key(&mut rt, "files-inline-in-root");
    assert!(!rt.state.core.settings.files_inline_in_root);
    rt.update(|s, tx| s.apply_effects(vec![Effect::RefreshEntries], tx));
    rt.frame(1.0 / 30.0);
    assert!(root_file_entries(&rt).is_empty());
    click_settings_key(&mut rt, "files-inline-in-root");
    assert!(rt.state.core.settings.files_inline_in_root);
    rt.update(|s, tx| s.apply_effects(vec![Effect::RefreshEntries], tx));
    rt.frame(1.0 / 30.0);
    assert_eq!(root_file_entries(&rt).len(), 1);
}

#[test]
fn settings_files_ignore_patterns_and_max_results_apply_live_and_clamp() {
    let (_guard, mut rt) = test_runtime();
    let scope = inline_root_scope("per91-filters", &["skip.log", "keep.txt"]);
    let settings = Settings {
        files_scopes: vec![scope.clone()],
        ..Settings::default()
    };
    rt.update(|s, _| {
        s.core.settings = settings.clone();
        let index = s.core.files_index().expect("file index service");
        index.ensure_started(&settings);
    });
    wait_for_index_idle(&rt);
    open_files_settings(&mut rt);

    rt.with_window("settings", |settings_rt| {
        settings_rt.update(|s, _| {
            s.files_ignore_input
                .replace_text("*.log\nbuild/**");
        });
    })
    .unwrap();
    click_settings_key(&mut rt, "files-ignore-patterns-apply");
    assert_eq!(
        rt.state.core.settings.files_ignore_patterns,
        vec!["*.log".to_string(), "build/**".to_string()]
    );
    assert_eq!(
        rt.state
            .core
            .files_index()
            .expect("index")
            .config()
            .ignore_patterns,
        rt.state.core.settings.files_ignore_patterns
    );
    wait_for_index_idle(&rt);
    let records = rt.state.core.files_index().expect("index").snapshot().records;
    assert!(records.iter().all(|record| record.path != scope.join("skip.log")));
    assert!(records.iter().any(|record| record.path == scope.join("keep.txt")));

    for (input, expected) in [("5", 10), ("500", 200), ("73", 73)] {
        rt.with_window("settings", |settings_rt| {
            settings_rt.update(|s, _| s.files_max_results_input.replace_text(input));
        })
        .unwrap();
        click_settings_key(&mut rt, "files-max-results-apply");
        assert_eq!(rt.state.core.settings.files_max_results, expected);
        assert_eq!(rt.state.files_max_results_input.text, expected.to_string());
        assert_eq!(crate::storage::load_settings().files_max_results, expected);
    }

    rt.with_window("settings", |settings_rt| {
        settings_rt.update(|s, _| s.files_max_results_input.replace_text("not a number"));
    })
    .unwrap();
    click_settings_key(&mut rt, "files-max-results-apply");
    assert_eq!(rt.state.core.settings.files_max_results, 73);
    assert!(rt
        .state
        .toast
        .as_ref()
        .is_some_and(|(message, _)| message.contains("between 10 and 200")));
}

#[test]
fn settings_files_ignore_sdk_folders_applies_live_and_persists() {
    let (_guard, mut rt) = test_runtime();
    let scope = inline_root_scope(
        "per91-sdks",
        &[
            "keep.txt",
            "Android/Sdk/platforms/android-36/icon.png",
            "Desktop/SDK/flutter/bin/cache/tool.txt",
            "Tools/jdk-21.0.2/bin/java.txt",
            "Dev/app/android/app/src/main/Main.txt",
        ],
    );
    let settings = Settings {
        files_scopes: vec![scope.clone()],
        ..Settings::default()
    };
    rt.update(|s, _| {
        s.core.settings = settings.clone();
        let index = s.core.files_index().expect("file index service");
        index.ensure_started(&settings);
    });
    wait_for_index_idle(&rt);
    let has_path = |rt: &Runtime<PaletteView>, rel: &str| -> bool {
        rt.state
            .core
            .files_index()
            .expect("file index service")
            .snapshot()
            .records
            .iter()
            .any(|record| record.path == scope.join(rel))
    };
    assert!(has_path(&rt, "keep.txt"));
    assert!(has_path(&rt, "Android/Sdk/platforms/android-36/icon.png"));
    assert!(has_path(&rt, "Desktop/SDK/flutter/bin/cache/tool.txt"));
    assert!(has_path(&rt, "Tools/jdk-21.0.2/bin/java.txt"));
    assert!(
        has_path(&rt, "Dev/app/android/app/src/main/Main.txt"),
        "project android folder is not an SDK root"
    );
    open_files_settings(&mut rt);

    click_settings_key(&mut rt, "files-ignore-sdk-folders");
    assert!(rt.state.core.settings.files_ignore_sdk_folders);
    assert!(
        rt.state
            .core
            .files_index()
            .expect("index")
            .config()
            .ignore_sdk_folders
    );
    wait_for_index_idle(&rt);
    assert!(has_path(&rt, "keep.txt"));
    assert!(!has_path(&rt, "Android/Sdk/platforms/android-36/icon.png"));
    assert!(!has_path(&rt, "Desktop/SDK/flutter/bin/cache/tool.txt"));
    assert!(!has_path(&rt, "Tools/jdk-21.0.2/bin/java.txt"));
    assert!(has_path(&rt, "Dev/app/android/app/src/main/Main.txt"));
    assert_eq!(
        crate::storage::load_settings().files_ignore_sdk_folders,
        true
    );

    click_settings_key(&mut rt, "files-ignore-sdk-folders");
    assert!(!rt.state.core.settings.files_ignore_sdk_folders);
    wait_for_index_idle(&rt);
    assert!(has_path(&rt, "Android/Sdk/platforms/android-36/icon.png"));
    assert!(has_path(&rt, "Desktop/SDK/flutter/bin/cache/tool.txt"));
    assert_eq!(
        crate::storage::load_settings().files_ignore_sdk_folders,
        false
    );
}

#[test]
fn settings_files_reset_restores_defaults_and_syncs_index() {
    let (_guard, mut rt) = test_runtime();
    let scope = files_fixture_dir("per91-reset");
    open_files_settings(&mut rt);

    rt.update(|s, tx| {
        s.core.settings.files_scopes = vec![scope.clone()];
        s.core.settings.files_ignore_patterns = vec!["*.log".into()];
        s.core.settings.files_include_hidden = true;
        s.core.settings.files_ignore_code_files = true;
        s.core.settings.files_ignore_sdk_folders = true;
        s.core.settings.files_inline_in_root = false;
        s.core.settings.files_max_results = 123;
        s.sync_files_settings_inputs();
        s.apply_files_settings(tx);
    });
    rt.frame(1.0 / 30.0);
    rt.with_window("settings", |settings_rt| {
        settings_rt.frame(0.0);
        assert_eq!(settings_rt.state.files_max_results_input.text, "123");
        assert_eq!(settings_rt.state.files_ignore_input.text, "*.log");
    })
    .unwrap();

    click_settings_key(&mut rt, "files-reset");
    let settings = &rt.state.core.settings;
    assert_eq!(settings.files_scopes, default_files_scopes());
    assert!(settings.files_ignore_patterns.is_empty());
    assert!(!settings.files_include_hidden);
    assert!(!settings.files_ignore_code_files);
    assert!(!settings.files_ignore_sdk_folders);
    assert!(settings.files_inline_in_root);
    assert_eq!(settings.files_max_results, 50);
    assert_eq!(rt.state.files_ignore_input.text, "");
    assert_eq!(rt.state.files_max_results_input.text, "50");

    let index = rt.state.core.files_index().expect("index");
    assert_eq!(index.config().scopes, default_files_scopes());
    assert!(!index.started(), "reset must keep an unstarted index lazy");
    let reloaded = crate::storage::load_settings();
    assert_eq!(reloaded.files_scopes, default_files_scopes());
    assert_eq!(reloaded.files_max_results, 50);
    assert!(reloaded.files_inline_in_root);
    assert!(!reloaded.files_ignore_sdk_folders);
}

#[test]
fn settings_files_old_settings_json_loads_defaults() {
    let (_guard, mut rt) = test_runtime();
    std::fs::write(
        crate::storage::settings_path(),
        r#"{"clipboard_max_items": 42}"#,
    )
    .expect("write legacy settings");
    let loaded = crate::app::AppCore::new().settings;
    assert_eq!(loaded.clipboard_max_items, 42);
    assert_eq!(loaded.files_scopes, default_files_scopes());
    assert!(loaded.files_ignore_patterns.is_empty());
    assert!(!loaded.files_include_hidden);
    assert!(!loaded.files_ignore_code_files);
    assert!(!loaded.files_ignore_sdk_folders);
    assert!(loaded.files_inline_in_root);
    assert_eq!(loaded.files_max_results, 50);

    rt.update(|s, _| s.core.settings = loaded);
    open_files_settings(&mut rt);
    rt.with_window("settings", |settings_rt| {
        settings_rt.frame(0.0);
        assert!(settings_rt.find("settings-files").is_some());
        assert_eq!(settings_rt.state.files_max_results_input.text, "50");
        assert_eq!(settings_rt.state.files_ignore_input.text, "");
    })
    .unwrap();
}

#[test]
fn agent_mode_folder_picker_is_dry_run() {
    let (_guard, _rt) = test_runtime();
    assert!(crate::runtime::is_agent());
    assert_eq!(folder_picker::system_folder_picker().pick_folder(), Ok(None));
}
// ---------------------------------------------------------------------------
// Emoji Picker

fn open_emoji_via_command(rt: &mut Runtime<PaletteView>) {
    rt.update(|s, tx| {
        let effects = s.core.execute(
            &ActionCommand::RunCommand("emoji-picker".into()),
            "",
            now_secs(),
        );
        s.apply_effects(effects, tx);
    });
    rt.frame(1.0 / 30.0);
}

#[test]
fn emoji_picker_opens_from_root_search_and_renders_grid() {
    let (_guard, mut rt) = test_runtime();
    let command = rt
        .state
        .core
        .command_by_id("emoji-picker")
        .expect("emoji command");
    assert_eq!(command.title, "Emoji Picker");
    assert_eq!(command.view, Some(CommandView::Emoji));
    assert_eq!(
        command.default_hotkey,
        Some(Hotkey::parse("ctrl+alt+e").unwrap())
    );

    rt.key(key(Key::Text("emoji".into()), Mods::default()));
    rt.frame(1.0 / 30.0);
    let index = rt
        .state
        .flat_entries
        .iter()
        .position(|ranked| ranked.entry.id == "cmd:emoji-picker")
        .expect("emoji command in root results");
    rt.update(|s, _| s.selected = index);
    rt.key(key(Key::Enter, Mods::default()));
    rt.frame(1.0 / 30.0);

    assert!(rt.state.emoji_open);
    assert!(rt.state.query.is_empty());
    assert!(rt.find("emoji-header").is_some());
    assert!(rt.find("emoji-grid").is_some());
    assert!(rt.find("emoji-cell-0").is_some());
    assert!(rt.find("emoji-filter-trigger").is_some());
    assert!(rt.find("emoji-skin-trigger").is_some());
    assert!(rt.find("emoji-back").is_some());
    assert_eq!(rt.state.emoji_items[0].def().emoji, "😀");
    assert_eq!(rt.state.emoji_sections[0].title, "Smileys & Emotion");
}

#[test]
fn emoji_view_searches_skin_tones_and_escapes_back() {
    let (_guard, mut rt) = test_runtime();
    open_emoji_via_command(&mut rt);
    rt.key(key(Key::Text("wave".into()), Mods::default()));
    rt.frame(1.0 / 30.0);
    assert_eq!(rt.state.emoji_items[0].def().shortcode, "wave");
    assert_eq!(rt.state.emoji_items[0].glyph.as_ref(), "👋");
    assert_eq!(rt.state.emoji_sections[0].title, "Results");

    rt.update(|s, tx| {
        s.execute_action(
            ActionCommand::EmojiSetSkinTone(crate::core::settings::EmojiSkinTone::Medium),
            tx,
        );
    });
    rt.frame(1.0 / 30.0);
    assert_eq!(
        rt.state.core.settings.emoji_skin_tone,
        crate::core::settings::EmojiSkinTone::Medium
    );
    assert_eq!(rt.state.emoji_items[0].glyph.as_ref(), "👋🏽");
    let reloaded = crate::storage::load_settings();
    assert_eq!(
        reloaded.emoji_skin_tone,
        crate::core::settings::EmojiSkinTone::Medium
    );

    rt.key(key(Key::Escape, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(rt.state.emoji_open);
    assert!(rt.state.query.is_empty());
    assert_eq!(rt.state.emoji_items[0].glyph.as_ref(), "😀");

    rt.key(key(Key::Escape, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(!rt.state.emoji_open);
    assert!(rt.find("palette-header").is_some());
    assert!(rt.find("emoji-header").is_none());
}

#[test]
fn emoji_paste_closes_palette_and_records_recent_emoji() {
    let (_guard, mut rt) = test_runtime();
    open_emoji_via_command(&mut rt);
    rt.key(key(Key::Text("wave".into()), Mods::default()));
    rt.frame(1.0 / 30.0);
    rt.key(key(Key::Enter, Mods::default()));
    rt.frame(1.0 / 30.0);

    assert!(!rt.state.visible);
    assert!(!rt.state.emoji_open);
    assert_eq!(rt.state.core.emoji_history.entries.len(), 1);
    assert_eq!(rt.state.core.emoji_history.entries[0].shortcode, "wave");
    assert_eq!(rt.state.core.emoji_history.entries[0].glyph, "👋");
    assert!(crate::storage::emoji_history_path().exists());
    assert_eq!(
        crate::storage::load_emoji_history().entries[0].shortcode,
        "wave"
    );

    open_emoji_via_command(&mut rt);
    rt.frame(1.0 / 30.0);
    assert_eq!(rt.state.emoji_sections[0].title, "Recently Used");
    assert_eq!(rt.state.emoji_items[0].glyph.as_ref(), "👋");
    assert!(rt.state.emoji_items[0].recent);
}

#[test]
fn emoji_ctrl_enter_copies_and_stays_open() {
    let (_guard, mut rt) = test_runtime();
    open_emoji_via_command(&mut rt);
    rt.key(key(Key::Text("tears of joy".into()), Mods::default()));
    rt.frame(1.0 / 30.0);
    let joy_index = rt
        .state
        .emoji_items
        .iter()
        .position(|item| item.def().shortcode == "joy")
        .expect("joy emoji in results");
    rt.update(|s, _| s.emoji_selected = joy_index);
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods {
            ctrl: true,
            cmd: true,
            ..Mods::default()
        },
    });
    rt.frame(1.0 / 30.0);
    assert!(rt.state.visible);
    assert!(rt.state.emoji_open);
    assert_eq!(rt.state.core.emoji_history.entries[0].shortcode, "joy");
    assert_eq!(rt.state.core.emoji_history.entries[0].glyph, "😂");
    assert!(rt.state.toast.is_some());

    rt.key(key(Key::Escape, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert_eq!(
        rt.state.emoji_sections[0].title, "Recently Used",
        "clearing the query should reveal the refreshed recent section"
    );
    assert_eq!(rt.state.emoji_items[0].def().shortcode, "joy");
}

#[test]
fn emoji_view_category_and_skin_dropdowns_work_from_keyboard() {
    let (_guard, mut rt) = test_runtime();
    open_emoji_via_command(&mut rt);
    rt.key(key(Key::Tab, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(rt.state.emoji_filter_open);
    assert!(rt.find("emoji-filter-content").is_some());
    rt.key(key(Key::Down, Mods::default()));
    rt.key(key(Key::Down, Mods::default()));
    rt.key(key(Key::Enter, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(!rt.state.emoji_filter_open);
    assert_eq!(
        rt.state.emoji_filter,
        crate::features::emoji::EmojiFilter::Category(
            crate::features::emoji::EmojiCategory::Smileys
        )
    );
    assert!(
        rt.state
            .emoji_items
            .iter()
            .all(|item| item.def().category == crate::features::emoji::EmojiCategory::Smileys)
    );

    rt.key(KeyEvent {
        key: Key::Command('t'),
        mods: Mods {
            ctrl: true,
            cmd: true,
            ..Mods::default()
        },
    });
    rt.frame(1.0 / 30.0);
    assert!(rt.state.emoji_skin_open);
    assert!(rt.find("emoji-skin-content").is_some());
    rt.key(key(Key::Down, Mods::default()));
    rt.key(key(Key::Enter, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(!rt.state.emoji_skin_open);
    assert_eq!(
        rt.state.core.settings.emoji_skin_tone,
        crate::core::settings::EmojiSkinTone::Light
    );
}

#[test]
fn emoji_default_hotkey_is_surfaced_in_actions_and_clear_disables_it() {
    let (_guard, mut rt) = test_runtime();
    let key = "cmd:emoji-picker";
    let default = Hotkey::parse("ctrl+alt+e").unwrap();
    let custom = Hotkey::parse("ctrl+shift+e").unwrap();
    assert_eq!(rt.state.core.effective_hotkey(key), Some(default.clone()));
    assert!(rt.state.core.bindings().iter().any(|binding| {
        binding.hotkey == default
            && binding.target
                == crate::core::hotkey::HotkeyTarget::RunCommand("emoji-picker".into())
    }));
    let entry = rt
        .state
        .core
        .entry_by_preference_key(key)
        .expect("emoji picker entry");
    let configure = rt
        .state
        .core
        .actions_for(&entry, now_secs())
        .into_iter()
        .find(|action| action.title == "Configure Command")
        .expect("configure command submenu");
    assert!(configure
        .children
        .iter()
        .any(|action| action.title == "Delete Hotkey"));

    rt.update(|s, _| s.core.set_hotkey(key, custom.clone()));
    assert_eq!(rt.state.core.effective_hotkey(key), Some(custom.clone()));
    let bindings = rt.state.core.bindings();
    assert!(bindings.iter().any(|binding| {
        binding.hotkey == custom
            && binding.target
                == crate::core::hotkey::HotkeyTarget::OpenEntry(key.into())
    }));
    assert!(!bindings.iter().any(|binding| binding.hotkey == default));

    rt.update(|s, tx| {
        let effects = s.core.execute(
            &ActionCommand::ClearHotkey {
                preference_key: key.into(),
            },
            "",
            now_secs(),
        );
        assert!(effects.iter().any(|effect| matches!(effect, Effect::RefreshHotkeys)));
        s.apply_effects(effects, tx);
    });
    assert_eq!(rt.state.core.effective_hotkey(key), None);
    assert!(rt.state.core.settings.cleared_hotkeys.contains(key));
    assert!(!rt.state.core.bindings().iter().any(|binding| {
        binding.hotkey == custom
            || binding.target == crate::core::hotkey::HotkeyTarget::RunCommand("emoji-picker".into())
            || binding.target == crate::core::hotkey::HotkeyTarget::OpenEntry(key.into())
    }));
    let entry = rt
        .state
        .core
        .entry_by_preference_key(key)
        .expect("emoji picker entry");
    let configure = rt
        .state
        .core
        .actions_for(&entry, now_secs())
        .into_iter()
        .find(|action| action.title == "Configure Command")
        .expect("configure command submenu");
    assert!(!configure
        .children
        .iter()
        .any(|action| action.title == "Delete Hotkey"));
}

#[test]
fn emoji_view_ctrl_k_action_panel_lists_emoji_actions_and_skin_tones() {
    let (_guard, mut rt) = test_runtime();
    open_emoji_via_command(&mut rt);
    rt.key(key(Key::Text("wave".into()), Mods::default()));
    rt.frame(1.0 / 30.0);
    rt.key(ctrl('k'));
    rt.frame(1.0 / 30.0);
    let panel = rt.state.action_panel.as_ref().expect("emoji action panel");
    let actions = &panel.current_level().actions;
    assert_eq!(actions[0].title, "Paste Emoji");
    assert!(actions[0].primary);
    assert_eq!(actions[1].title, "Copy Emoji");
    assert!(
        actions
            .iter()
            .any(|action| action.title == "Copy Emoji Name")
    );
    assert!(
        actions
            .iter()
            .any(|action| action.title == "Copy Shortcode")
    );
    let skin = actions
        .iter()
        .find(|action| action.title == "Skin Tone")
        .expect("skin tone submenu");
    assert_eq!(
        skin.children.len(),
        crate::core::settings::EmojiSkinTone::ALL.len()
    );
    assert!(rt.find("action-row-0").is_some());
    rt.key(key(Key::Escape, Mods::default()));
    rt.frame(1.0 / 30.0);
    assert!(rt.state.action_panel.is_none());
    assert!(rt.state.emoji_open);
}
