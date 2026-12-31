use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use rune::{App, AppSpec, Env, Key, KeyEvent, Mods, Runtime};

use crate::app::{Effect, now_secs};
use crate::core::clipboard::ClipboardPayload;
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
    })
    .unwrap();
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
        ignore_patterns: settings.files_ignore_patterns.clone(),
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
        ignore_patterns: settings.files_ignore_patterns.clone(),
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
        ignore_patterns: Vec::new(),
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
    assert!(crate::storage::files_index_path().exists());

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
