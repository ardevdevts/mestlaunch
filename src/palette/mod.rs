use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::input::InputState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

use crate::app::{now_secs, AppCore};
use crate::core::clipboard::{ClipboardFilter, ClipboardItem};
use crate::core::fuzzy::match_query;
use crate::core::hotkey::HotkeyTarget;
use crate::core::ranking::{RankedEntry, Section};
use crate::core::settings::BackgroundMaterial;
use crate::core::{ActionSpec, Entry, EntryKind, SettingsTab};
use crate::platform::{self, GlobalHotkey};
use crate::ui::{
    set_background_opacity as set_global_background_opacity, set_ui_scale,
    sync_component_window_theme, sp, HEADER_HEIGHT, PaletteTheme,
};

mod actions;
mod clipboard;
mod hotkeys;
mod input;
mod lifecycle;
mod render;
mod settings;
mod settings_controls;
mod settings_window;

#[derive(Clone)]
enum PaletteRow {
    Header { title: &'static str },
    Entry { entry_index: usize },
}

#[derive(Clone)]
enum ClipboardRow {
    Header { title: &'static str },
    Item { index: usize },
}

#[derive(Clone)]
struct ActionLevel {
    title: String,
    actions: Vec<ActionSpec>,
}

struct ActionPanelState {
    levels: Vec<ActionLevel>,
    selected: usize,
    query: String,
}

#[derive(Clone)]
enum ModalState {
    HotkeyRecorder {
        target: HotkeyTarget,
        title: String,
        conflict: Option<String>,
    },
    AliasInput {
        preference_key: String,
        title: String,
    },
    ClipboardRename {
        id: String,
        title: String,
    },
    CalculatorHistory {
        selected: usize,
    },
}

pub struct PaletteView {
    core: AppCore,
    focus_handle: FocusHandle,
    search_input: Entity<InputState>,
    action_search_input: Entity<InputState>,
    alias_input: Entity<InputState>,
    font_family_input: Entity<InputState>,
    settings_search_input: Entity<InputState>,
    clipboard_rename_input: Entity<InputState>,
    clipboard_ignore_input: Entity<InputState>,
    query: String,
    sections: Vec<Section>,
    flat_entries: Vec<RankedEntry>,
    rows: Vec<PaletteRow>,
    selected: usize,
    scroll_handle: ScrollHandle,
    action_panel: Option<ActionPanelState>,
    action_scroll_handle: ScrollHandle,
    modal: Option<ModalState>,
    settings_tab: SettingsTab,
    settings_query: String,
    settings_entries: Vec<Entry>,
    settings_selected: usize,
    settings_scroll_handle: ScrollHandle,
    clipboard_open: bool,
    clipboard_rows: Vec<ClipboardRow>,
    clipboard_filter: ClipboardFilter,
    clipboard_filter_open: bool,
    clipboard_filter_selected: usize,
    clipboard_items: Vec<ClipboardItem>,
    clipboard_selected: usize,
    clipboard_scroll_handle: ScrollHandle,
    clipboard_thumbs: HashMap<String, Arc<Vec<u8>>>,
    clipboard_preview_image: Option<(String, Arc<Vec<u8>>)>,
    clipboard_suppress_until: Option<Instant>,
    previous_foreground: Option<isize>,
    _clipboard_watcher: Option<platform::ClipboardWatcher>,
    tray: Option<platform::TrayIcon>,
    toast: Option<(String, Instant)>,
    hwnd: Option<isize>,
    window_handle: AnyWindowHandle,
    settings_window: Option<AnyWindowHandle>,
    settings_focus_handle: Option<FocusHandle>,
    visible: bool,
    has_been_active: bool,
    compact_layout: bool,
    window_animation_generation: u64,
    window_origin: Option<Point<Pixels>>,
    window_position_save_generation: u64,
    window_position_apply_generation: u64,
    window_position_ready: bool,
    window_drag_armed: bool,
    hotkeys: Vec<GlobalHotkey>,
    hotkey_targets: HashMap<u32, HotkeyTarget>,
    hotkey_errors: Vec<String>,
    hotkey_tx: async_channel::Sender<u32>,
    key_intercepted: bool,
    _subscriptions: Vec<Subscription>,
}

impl PaletteView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let core = AppCore::new();
        let search_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search for apps and commands...")
                .clean_on_escape()
        });
        let action_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search for actions…")
        });
        let alias_input = cx.new(|cx| InputState::new(window, cx).placeholder("Type an alias…"));
        let font_family_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if cfg!(windows) {
                "Font family, e.g. Segoe UI"
            } else {
                "Font family, e.g. Noto Sans"
            })
        });
        let settings_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search commands and applications…")
        });
        let clipboard_rename_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Type a name for this entry…")
        });
        let clipboard_ignore_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("App name, e.g. KeePassXC")
        });
        let focus_handle = cx.focus_handle();
        let agent = crate::runtime::is_agent();
        let (hotkey_tx, hotkey_rx) = async_channel::unbounded::<u32>();
        let (clipboard_tx, clipboard_rx) = async_channel::unbounded::<()>();
        let clipboard_watcher = if agent {
            drop(clipboard_tx);
            None
        } else {
            match platform::ClipboardWatcher::start(clipboard_tx) {
                Ok(watcher) => Some(watcher),
                Err(error) => {
                    eprintln!("mestlauch: clipboard watcher unavailable: {error}");
                    None
                }
            }
        };
        let (tray_tx, tray_rx) = async_channel::unbounded::<platform::TrayEvent>();
        let tray = if agent {
            drop(tray_tx);
            None
        } else {
            match platform::TrayIcon::start(tray_tx) {
                Ok(tray) => Some(tray),
                Err(error) => {
                    eprintln!("mestlauch: system tray unavailable: {error}");
                    None
                }
            }
        };
        let hwnd = platform::window_hwnd(window);
        let material = core.settings.background_material;
        let opacity = if material == BackgroundMaterial::None {
            1.0
        } else {
            core.settings.background_opacity
        };
        set_global_background_opacity(opacity);
        window.set_background_appearance(platform::window_background(material));
        if let Some(hwnd) = hwnd {
            platform::apply_window_effects(hwnd, material);
            platform::apply_window_icon(hwnd);
            platform::hide_from_taskbar(hwnd);
        }

        let compact_layout = core.settings.compact_empty_state;
        let window_origin = window.bounds().origin;
        let mut view = Self {
            core,
            focus_handle,
            search_input,
            action_search_input,
            alias_input,
            font_family_input,
            settings_search_input,
            clipboard_rename_input,
            clipboard_ignore_input,
            query: String::new(),
            sections: Vec::new(),
            flat_entries: Vec::new(),
            rows: Vec::new(),
            selected: 0,
            scroll_handle: ScrollHandle::new(),
            action_panel: None,
            action_scroll_handle: ScrollHandle::new(),
            modal: None,
            settings_tab: SettingsTab::General,
            settings_query: String::new(),
            settings_entries: Vec::new(),
            settings_selected: 0,
            settings_scroll_handle: ScrollHandle::new(),
            clipboard_open: false,
            clipboard_rows: Vec::new(),
            clipboard_filter: ClipboardFilter::All,
            clipboard_filter_open: false,
            clipboard_filter_selected: 0,
            clipboard_items: Vec::new(),
            clipboard_selected: 0,
            clipboard_scroll_handle: ScrollHandle::new(),
            clipboard_thumbs: HashMap::new(),
            clipboard_preview_image: None,
            clipboard_suppress_until: None,
            previous_foreground: None,
            _clipboard_watcher: clipboard_watcher,
            tray,
            toast: None,
            hwnd,
            window_handle: window.window_handle(),
            settings_window: None,
            settings_focus_handle: None,
            visible: true,
            has_been_active: window.is_window_active(),
            compact_layout,
            window_animation_generation: 0,
            window_origin: Some(window_origin),
            window_position_save_generation: 0,
            window_position_apply_generation: 0,
            window_position_ready: crate::runtime::is_agent(),
            window_drag_armed: false,
            hotkeys: Vec::new(),
            hotkey_targets: HashMap::new(),
            hotkey_errors: Vec::new(),
            hotkey_tx,
            key_intercepted: false,
            _subscriptions: Vec::new(),
        };
        view.install_subscriptions(window, cx);
        view.refresh_results();
        view.refresh_settings_entries();
        if !agent {
            view.reload_hotkeys(cx);
        }
        let font_family = view.core.settings.font_family.clone();
        view.font_family_input
            .update(cx, |state, cx| state.set_value(font_family, window, cx));
        let rem = view.core.settings.font_size * view.core.settings.ui_scale;
        window.set_rem_size(px(rem));
        view.focus_search(window, cx);

        cx.spawn_in(window, async move |this, cx| {
            while let Ok(event_id) = hotkey_rx.recv().await {
                update_palette_window(&this, cx, |view, window, cx| {
                    view.on_hotkey_event(event_id, window, cx);
                });
            }
        })
        .detach();

        if agent {
            let tx = view.hotkey_tx.clone();
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(1500))
                    .await;
                update_palette_window(&this, cx, |view, window, cx| {
                    view.hotkey_targets.insert(0, HotkeyTarget::ToggleLauncher);
                    view.show(window, cx);
                });
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                update_palette_window(&this, cx, |view, window, cx| {
                    view.open_settings_window(SettingsTab::General, window, cx);
                });
                cx.background_executor()
                    .timer(Duration::from_millis(1500))
                    .await;
                let _ = tx.try_send(0);
                cx.background_executor()
                    .timer(Duration::from_millis(1500))
                    .await;
                let _ = tx.try_send(0);
            })
            .detach();
        }

        cx.spawn_in(window, async move |this, cx| {
            while clipboard_rx.recv().await.is_ok() {
                cx.background_executor()
                    .timer(Duration::from_millis(90))
                    .await;
                while clipboard_rx.try_recv().is_ok() {}
                update_palette_window(&this, cx, |view, window, cx| {
                    view.capture_clipboard_now(window, cx);
                });
            }
        })
        .detach();

        cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = tray_rx.recv().await {
                update_palette_window(&this, cx, |view, window, cx| {
                    view.on_tray_event(event, window, cx);
                });
            }
        })
        .detach();

        if !agent {
            view.capture_clipboard_now(window, cx);
        }
        view
    }

    fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_input
            .update(cx, |state, cx| state.focus(window, cx));
    }

    pub(super) fn compact_empty_state(&self) -> bool {
        self.core.settings.compact_empty_state
            && self.query.trim().is_empty()
            && !self.clipboard_open
            && self.action_panel.is_none()
            && self.modal.is_none()
    }

    pub(super) fn sync_compact_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let compact = self.compact_empty_state();
        if compact == self.compact_layout {
            return;
        }
        self.compact_layout = compact;
        let width = self.core.settings.window_width;
        let height = if compact {
            HEADER_HEIGHT
        } else {
            self.core.settings.window_height
        };
        if window.window_handle() == self.window_handle {
            self.animate_palette_window_size(width, height, window, cx);
        } else {
            self.window_animation_generation = self.window_animation_generation.wrapping_add(1);
            let _ = self.window_handle.update(cx, |_, window, _| {
                let target = palette_outer_size(width, height, window);
                window.resize(target);
            });
        }
        cx.notify();
    }

    pub(super) fn begin_window_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.window_drag_armed = false;
        self.window_position_apply_generation =
            self.window_position_apply_generation.wrapping_add(1);
        self.window_position_ready = true;
        self.window_origin = Some(window.bounds().origin);
        cx.stop_active_drag(window);
        #[cfg(target_os = "windows")]
        platform::start_window_move(window);
        #[cfg(not(target_os = "windows"))]
        window.start_window_move();
    }

    pub(super) fn schedule_window_position_save(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.window_position_save_generation =
            self.window_position_save_generation.wrapping_add(1);
        let generation = self.window_position_save_generation;
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let _ = this.update(cx, |view, _| {
                if view.window_position_save_generation == generation {
                    view.core.save();
                }
            });
        })
        .detach();
    }

    fn animate_palette_window_size(
        &mut self,
        width: f32,
        height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = palette_outer_size(width, height, window);
        let current = window.window_bounds().get_bounds().size;
        self.window_animation_generation = self.window_animation_generation.wrapping_add(1);
        let generation = self.window_animation_generation;
        if (current.width - target.width).abs() < px(1.0)
            && (current.height - target.height).abs() < px(1.0)
        {
            window.resize(target);
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            const DURATION_MS: f32 = 180.0;
            let started = Instant::now();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let progress =
                    (started.elapsed().as_secs_f32() * 1000.0 / DURATION_MS).clamp(0.0, 1.0);
                let eased = 1.0 - (1.0 - progress).powi(3);
                let width = current.width + (target.width - current.width) * eased;
                let height = current.height + (target.height - current.height) * eased;
                let keep_going = cx
                    .update(|window, cx| {
                        this.update(cx, |view, cx| {
                            if view.window_animation_generation != generation {
                                return false;
                            }
                            window.resize(size(width, height));
                            cx.notify();
                            progress < 1.0
                        })
                        .unwrap_or(false)
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn refresh_results(&mut self) {
        let now = now_secs();
        self.sections = if self.query.trim().is_empty() {
            self.empty_query_sections(now)
        } else {
            self.core.search(&self.query, now)
        };
        self.flat_entries.clear();
        self.rows.clear();
        for section in &self.sections {
            self.rows.push(PaletteRow::Header {
                title: section.title,
            });
            for ranked in &section.entries {
                let entry_index = self.flat_entries.len();
                self.flat_entries.push(ranked.clone());
                self.rows.push(PaletteRow::Entry { entry_index });
            }
        }
        if self.flat_entries.is_empty() {
            self.selected = 0;
        } else if self.selected >= self.flat_entries.len() {
            self.selected = self.flat_entries.len() - 1;
        }
        self.scroll_to_selected();
    }

    fn empty_query_sections(&self, now: f64) -> Vec<Section> {
        let ranked: Vec<RankedEntry> = self
            .core
            .search("", now)
            .into_iter()
            .flat_map(|section| section.entries)
            .collect();
        let mut favorites = Vec::new();
        let mut suggestions = Vec::new();
        for ranked_entry in ranked {
            if self
                .core
                .settings
                .is_favorite(&ranked_entry.entry.preference_key)
            {
                favorites.push(ranked_entry);
            } else {
                suggestions.push(ranked_entry);
            }
        }
        suggestions.sort_by(|a, b| {
            b.frecency
                .partial_cmp(&a.frecency)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    suggestion_priority(a.entry.kind).cmp(&suggestion_priority(b.entry.kind))
                })
                .then_with(|| {
                    a.entry
                        .name
                        .to_lowercase()
                        .cmp(&b.entry.name.to_lowercase())
                })
        });
        suggestions.truncate(8);
        let mut sections = Vec::new();
        if !favorites.is_empty() {
            sections.push(Section {
                kind: EntryKind::Application,
                title: "Favorites",
                entries: favorites,
            });
        }
        if !suggestions.is_empty() {
            sections.push(Section {
                kind: EntryKind::Application,
                title: "Suggestions",
                entries: suggestions,
            });
        }
        sections
    }

    fn scroll_to_selected(&self) {
        if let Some(row_index) = self.rows.iter().position(|row| {
            matches!(row, PaletteRow::Entry { entry_index } if *entry_index == self.selected)
        }) {
            self.scroll_handle.scroll_to_item(row_index);
        }
    }

    fn refresh_settings_entries(&mut self) {
        let query = self.settings_query.trim();
        let entries = self.core.settings_entries();
        let filtered: Vec<Entry> = entries
            .into_iter()
            .filter(|entry| match self.settings_tab {
                SettingsTab::Applications => entry.kind == EntryKind::Application,
                _ => true,
            })
            .filter(|entry| {
                query.is_empty()
                    || match_query(query, &entry.name).is_some()
                    || entry
                        .subtitle
                        .as_deref()
                        .map(|subtitle| match_query(query, subtitle).is_some())
                        .unwrap_or(false)
                    || entry
                        .keywords
                        .iter()
                        .any(|keyword| match_query(query, keyword).is_some())
            })
            .collect();
        self.settings_entries = filtered;
        if self.settings_entries.is_empty() {
            self.settings_selected = 0;
        } else if self.settings_selected >= self.settings_entries.len() {
            self.settings_selected = self.settings_entries.len() - 1;
        }
        self.settings_scroll_handle
            .scroll_to_item(self.settings_selected);
    }



}

fn update_palette_window(
    this: &WeakEntity<PaletteView>,
    cx: &mut AsyncWindowContext,
    update: impl FnOnce(&mut PaletteView, &mut Window, &mut Context<PaletteView>),
) {
    let _ = cx.update(|window, cx| {
        let _ = this.update(cx, |view, cx| update(view, window, cx));
    });
}

/// Convert a desired visible palette size into the GPUI window size, including
/// the transparent shadow gutter drawn by gpui-component's client frame.
pub(super) fn palette_outer_size(width: f32, height: f32, window: &Window) -> Size<Pixels> {
    let paddings = gpui_kit::component::window_paddings(window);
    size(
        sp(width) + paddings.left + paddings.right,
        sp(height) + paddings.top + paddings.bottom,
    )
}

fn suggestion_priority(kind: EntryKind) -> u8 {
    match kind {
        EntryKind::Application => 0,
        EntryKind::Command => 1,
        EntryKind::SystemAction => 2,
        EntryKind::QueryResult => 3,
        EntryKind::Calculator => 4,
    }
}

pub fn open_palette(cx: &mut App) {
    let agent = crate::runtime::is_agent();
    if agent {
        eprintln!(
            "mestlauch[agent]: profile {} (hotkeys, tray, clipboard capture, focus and platform effects disabled)",
            crate::runtime::profile_label()
        );
    }
    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |theme| {
        theme.background = rgba(0x18181AFF).into();
    });
    // Theme::change resets the base theme, so the caret policy has to be set
    // after it. Blinking spawns a timer task that re-enters the App borrow
    // during input dispatch (gpui-base 1.1.0 blink_cursor) and panics the
    // process, which takes the global launcher hotkey down with it.
    gpui_kit::base::Theme::global_mut(cx).cursor_blink =
        gpui_kit::base::input::CursorBlink::steady();
    let settings = crate::storage::load_settings();
    set_ui_scale(settings.ui_scale);
    sync_component_window_theme(cx);
    let opacity = if settings.background_material == BackgroundMaterial::None {
        1.0
    } else {
        settings.background_opacity
    };
    set_global_background_opacity(opacity);
    let width = sp(settings.window_width);
    let compact_height = sp(HEADER_HEIGHT);
    let height = if settings.compact_empty_state {
        compact_height
    } else {
        sp(settings.window_height)
    };
    let shadow_padding = px(platform::window_frame_padding());
    let outer_width = width + shadow_padding;
    let outer_height = height + shadow_padding;
    let window_size = size(outer_width, outer_height);
    let saved_origin = settings.window_position.and_then(|[x, y]| {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let origin = point(px(x), px(y));
        let window_bounds = Bounds::new(origin, window_size);
        let visible = cx.displays().iter().any(|display| {
            let display_bounds = display.visible_bounds();
            window_bounds.origin.x < display_bounds.origin.x + display_bounds.size.width
                && window_bounds.origin.x + window_bounds.size.width > display_bounds.origin.x
                && window_bounds.origin.y < display_bounds.origin.y + display_bounds.size.height
                && window_bounds.origin.y + window_bounds.size.height > display_bounds.origin.y
        });
        visible.then_some(origin)
    });
    let (x, y) = saved_origin
        .map(|origin| (origin.x, origin.y))
        .unwrap_or_else(|| {
            cx.primary_display()
                .map(|display| {
                    let bounds = display.visible_bounds();
                    let x = bounds.origin.x + (bounds.size.width - outer_width) / 2.0;
                    let max_y = bounds.origin.y + bounds.size.height - outer_height - sp(24.0);
                    let y = (bounds.origin.y + sp(120.0))
                        .min(max_y)
                        .max(bounds.origin.y);
                    (x, y)
                })
                .unwrap_or((sp(100.0), sp(100.0)))
        });
    let initial_origin = point(x, y);
    let palette_width = settings.window_width;
    let palette_height = settings.window_height;
    let has_saved_position = saved_origin.is_some();
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: initial_origin,
            size: window_size,
        })),
        titlebar: Some(TitlebarOptions {
            title: Some("Mestlauch".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        window_background: platform::window_background(settings.background_material),
        app_id: Some("mestlauch".to_string()),
        kind: WindowKind::Normal,
        window_decorations: Some(WindowDecorations::Client),
        is_resizable: false,
        is_minimizable: false,
        focus: !agent,
        show: !agent,
        window_min_size: Some(size(outer_width, compact_height + shadow_padding)),
        ..Default::default()
    };
    open_window(options, cx, move |window, cx| {
        let view = cx.new(|cx| PaletteView::new(window, cx));
        platform::move_window(window, initial_origin);
        if agent
            && cfg!(target_os = "linux")
            && std::env::var_os("GPUI_KIT_DRIVER").is_none()
        {
            platform::hide_window(window);
        } else if !agent && cfg!(target_os = "linux") && platform::uses_x11_window() {
            platform::show_window(window);
            platform::move_window(window, initial_origin);
        }
        if !agent {
            // The X11 window manager applies its placement policy asynchronously
            // after the first map, which can overwrite the initial position.
            // Re-apply after mapping, then wait for the resulting configure to
            // settle before recording bounds changes as user moves.
            view.update(cx, |view, cx| {
                view.window_position_apply_generation =
                    view.window_position_apply_generation.wrapping_add(1);
                let generation = view.window_position_apply_generation;
                cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(120))
                        .await;
                    let _ = cx.update(|window, app_cx| {
                        let _ = this.update(app_cx, |view, cx| {
                            if view.window_position_apply_generation == generation {
                                platform::move_window(window, initial_origin);
                                if view.window_animation_generation == 0 {
                                    // Apply the actual frame gutter now that the
                                    // window has rendered at least once.
                                    let height = if view.compact_empty_state() {
                                        HEADER_HEIGHT
                                    } else {
                                        palette_height
                                    };
                                    let target =
                                        palette_outer_size(palette_width, height, window);
                                    let current = window.window_bounds().get_bounds().size;
                                    if (current.width - target.width).abs() > px(0.5)
                                        || (current.height - target.height).abs() > px(0.5)
                                    {
                                        window.resize(target);
                                    }
                                }
                            }
                            cx.notify();
                        });
                    });
                    cx.background_executor()
                        .timer(Duration::from_millis(120))
                        .await;
                    let _ = cx.update(|window, app_cx| {
                        let _ = this.update(app_cx, |view, cx| {
                            if view.window_position_apply_generation != generation {
                                return;
                            }
                            let origin = window.bounds().origin;
                            view.window_origin = Some(origin);
                            if !has_saved_position {
                                view.core.settings.window_position =
                                    Some([origin.x.as_f32(), origin.y.as_f32()]);
                                view.core.save();
                            }
                            view.window_position_ready = true;
                            cx.notify();
                        });
                    });
                })
                .detach();
            });
        }
        let palette = view.clone();
        window.on_window_should_close(cx, move |window, cx| {
            let _ = palette.update(cx, |view, cx| {
                view.hide(window, cx);
            });
            false
        });
        view
    })
    .detach_and_log_err(cx);
}
