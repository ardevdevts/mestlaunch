use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::label::Label;
use gpui_kit::component::switch::Switch;
use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::{h_flex, v_flex, Icon, Sizable as _, Theme, ThemeMode};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{now_secs, AppCore, Effect};
use crate::core::clipboard::{
    color_hex, file_name, fit_dimensions, parse_color, ClipboardFilter, ClipboardItem,
    ClipboardKind,
};
use crate::core::fuzzy::match_query;
use crate::core::hotkey::{is_modifier_key, Hotkey, HotkeyModifiers, HotkeyTarget};
use crate::core::ranking::{RankedEntry, Section};
use crate::core::settings::{BackgroundMaterial, ClipboardPrimaryAction};
use crate::core::{
    ActionCommand, ActionSpec, CommandView, Entry, EntryKind, EntryPayload, Icon as CoreIcon,
    SettingsTab,
};
use crate::platform::{self, GlobalHotkey};
use crate::ui::{
    icon_name, icon_tint, set_background_opacity as set_global_background_opacity,
    set_ui_scale, sp, PaletteTheme, ICON_SIZE, INLINE_ICON_SIZE, RADIUS_LG, RADIUS_MD, RADIUS_SM,
    ROW_HEIGHT,
};

mod settings_window;
use settings_window::SettingsView;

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
struct ActionSection {
    title: String,
    actions: Vec<ActionSpec>,
}

#[derive(Clone)]
struct ActionLevel {
    title: String,
    sections: Vec<ActionSection>,
}

struct ActionPanelState {
    entry: Entry,
    kind_label: String,
    levels: Vec<ActionLevel>,
    selected: usize,
    query: String,
}

impl ActionPanelState {
    fn current_level(&self) -> &ActionLevel {
        self.levels.last().expect("action panel always has a level")
    }

    fn filtered_sections(&self) -> Vec<ActionSection> {
        let query = self.query.trim();
        if query.is_empty() {
            return self.current_level().sections.clone();
        }
        let mut sections = Vec::new();
        for section in &self.current_level().sections {
            let actions: Vec<ActionSpec> = section
                .actions
                .iter()
                .filter(|action| match_query(query, &action.title).is_some())
                .cloned()
                .collect();
            if !actions.is_empty() {
                sections.push(ActionSection {
                    title: section.title.clone(),
                    actions,
                });
            }
        }
        sections
    }

    fn flat_actions(&self) -> Vec<ActionSpec> {
        self.filtered_sections()
            .into_iter()
            .flat_map(|section| section.actions)
            .collect()
    }

    fn clamp(&mut self) {
        let count = self.flat_actions().len();
        if count == 0 {
            self.selected = 0;
        } else if self.selected >= count {
            self.selected = count - 1;
        }
    }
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
            InputState::new(window, cx).placeholder("Font family, e.g. Segoe UI")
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
        let (hotkey_tx, hotkey_rx) = async_channel::unbounded::<u32>();
        let (clipboard_tx, clipboard_rx) = async_channel::unbounded::<()>();
        let clipboard_watcher = match platform::ClipboardWatcher::start(clipboard_tx) {
            Ok(watcher) => Some(watcher),
            Err(error) => {
                eprintln!("mestlauch: clipboard watcher unavailable: {error}");
                None
            }
        };
        let (tray_tx, tray_rx) = async_channel::unbounded::<platform::TrayEvent>();
        let tray = match platform::TrayIcon::start(tray_tx) {
            Ok(tray) => Some(tray),
            Err(error) => {
                eprintln!("mestlauch: system tray unavailable: {error}");
                None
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
        window.set_background_appearance(if material == BackgroundMaterial::None {
            WindowBackgroundAppearance::Opaque
        } else {
            WindowBackgroundAppearance::MicaBackdrop
        });
        if let Some(hwnd) = hwnd {
            platform::apply_window_effects(hwnd, material);
            platform::apply_window_icon(hwnd);
        }

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe_in(
            &search_input,
            window,
            |this: &mut Self, state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.query = state.read(cx).value().to_string();
                    if this.clipboard_open {
                        this.clipboard_selected = 0;
                        this.refresh_clipboard_items();
                    } else {
                        this.selected = 0;
                        this.refresh_results();
                    }
                    cx.notify();
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &action_search_input,
            window,
            |this: &mut Self, state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    if let Some(panel) = this.action_panel.as_mut() {
                        panel.query = state.read(cx).value().to_string();
                        panel.selected = 0;
                        panel.clamp();
                        cx.notify();
                    }
                }
            },
        ));
        subscriptions.push(cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.has_been_active = true;
            } else if this.visible && this.has_been_active {
                this.hide(window, cx);
            }
        }));
        let palette = cx.entity();
        let palette_window = window.window_handle();
        subscriptions.push(cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != palette_window {
                return;
            }
            let keystroke = &event.keystroke;
            let key = keystroke.key.as_str();
            let modifiers = keystroke.modifiers;
            let (visible, modal_open, action_panel_open, clipboard_open, filter_open) = {
                let view = palette.read(cx);
                (
                    view.visible,
                    view.modal.is_some(),
                    view.action_panel.is_some(),
                    view.clipboard_open,
                    view.clipboard_filter_open,
                )
            };
            if !visible || modal_open {
                return;
            }
            let ctrl = modifiers.control && !modifiers.alt && !modifiers.platform;
            let shift = modifiers.shift;
            let mut handled = false;
            let _ = palette.update(cx, |view, cx| {
                view.key_intercepted = false;
                if action_panel_open {
                    match key {
                        "escape" => {
                            view.action_panel_back(window, cx);
                            handled = true;
                        }
                        "up" => {
                            view.move_action_selection(-1, cx);
                            handled = true;
                        }
                        "down" => {
                            view.move_action_selection(1, cx);
                            handled = true;
                        }
                        "enter" if !modifiers.modified() => {
                            view.confirm_action_panel(window, cx);
                            handled = true;
                        }
                        "k" if ctrl && !shift => {
                            view.close_action_panel(window, cx);
                            handled = true;
                        }
                        _ => {}
                    }
                } else if clipboard_open {
                    if filter_open {
                        match key {
                            "escape" => {
                                view.clipboard_filter_open = false;
                                cx.notify();
                                handled = true;
                            }
                            "up" => {
                                view.move_clipboard_filter_selection(-1, cx);
                                handled = true;
                            }
                            "down" => {
                                view.move_clipboard_filter_selection(1, cx);
                                handled = true;
                            }
                            "enter" if !modifiers.modified() => {
                                view.apply_clipboard_filter_selection(cx);
                                handled = true;
                            }
                            "tab" => {
                                view.clipboard_filter_open = false;
                                cx.notify();
                                handled = true;
                            }
                            _ => {}
                        }
                    } else {
                        match key {
                            "escape" => {
                                view.clipboard_escape(window, cx);
                                handled = true;
                            }
                            "up" => {
                                view.move_clipboard_selection(-1, cx);
                                handled = true;
                            }
                            "down" => {
                                view.move_clipboard_selection(1, cx);
                                handled = true;
                            }
                            "enter" if !modifiers.modified() => {
                                view.confirm_clipboard_selection(window, cx);
                                handled = true;
                            }
                            "enter" if ctrl => {
                                view.copy_clipboard_selection(window, cx);
                                handled = true;
                            }
                            "k" if ctrl && !shift => {
                                view.open_clipboard_action_panel(window, cx);
                                handled = true;
                            }
                            "p" if ctrl && !shift => {
                                view.toggle_clipboard_filter_dropdown(cx);
                                handled = true;
                            }
                            "tab" if !modifiers.modified() => {
                                view.toggle_clipboard_filter_dropdown(cx);
                                handled = true;
                            }
                            "." if ctrl && !shift => {
                                view.toggle_clipboard_pin(window, cx);
                                handled = true;
                            }
                            "x" if ctrl && shift => {
                                view.clear_clipboard_history(window, cx);
                                handled = true;
                            }
                            "x" if ctrl && !shift => {
                                view.delete_clipboard_selection(window, cx);
                                handled = true;
                            }
                            "e" if ctrl && !shift => {
                                view.open_clipboard_rename(window, cx);
                                handled = true;
                            }
                            "v" if ctrl && shift => {
                                view.paste_clipboard_plain(window, cx);
                                handled = true;
                            }
                            _ => {}
                        }
                    }
                } else {
                    match key {
                        "escape" => {
                            if !view.query.is_empty() {
                                view.query.clear();
                                view.search_input
                                    .update(cx, |state, cx| state.set_value("", window, cx));
                                view.selected = 0;
                                view.refresh_results();
                                cx.notify();
                            } else {
                                view.hide(window, cx);
                            }
                            handled = true;
                        }
                        "up" => {
                            view.move_selection(-1, cx);
                            handled = true;
                        }
                        "down" => {
                            view.move_selection(1, cx);
                            handled = true;
                        }
                        "enter" if !modifiers.modified() => {
                            view.confirm_selected(window, cx);
                            handled = true;
                        }
                        "k" if ctrl && !shift => {
                            view.open_action_panel(window, cx);
                            handled = true;
                        }
                        "f" if ctrl && !shift => {
                            view.toggle_favorite_selection(window, cx);
                            handled = true;
                        }
                        "," if ctrl && !shift => {
                            view.open_settings_window(SettingsTab::General, window, cx);
                            handled = true;
                        }
                        "o" if ctrl && shift => {
                            view.reveal_selected_application(window, cx);
                            handled = true;
                        }
                        _ => {}
                    }
                }
                if handled {
                    view.key_intercepted = true;
                }
            });
            if handled {
                cx.stop_propagation();
            }
        }));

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
            hotkeys: Vec::new(),
            hotkey_targets: HashMap::new(),
            hotkey_errors: Vec::new(),
            hotkey_tx,
            key_intercepted: false,
            _subscriptions: subscriptions,
        };
        view.refresh_results();
        view.refresh_settings_entries();
        view.reload_hotkeys(cx);
        let font_family = view.core.settings.font_family.clone();
        view.font_family_input
            .update(cx, |state, cx| state.set_value(font_family, window, cx));
        let rem = view.core.settings.font_size * view.core.settings.ui_scale;
        window.set_rem_size(px(rem));
        view.focus_search(window, cx);

        cx.spawn_in(window, async move |this, cx| {
            while let Ok(event_id) = hotkey_rx.recv().await {
                let _ = this.update_in(cx, |view, window, cx| {
                    view.on_hotkey_event(event_id, window, cx);
                });
            }
        })
        .detach();

        cx.spawn_in(window, async move |this, cx| {
            while clipboard_rx.recv().await.is_ok() {
                cx.background_executor()
                    .timer(Duration::from_millis(90))
                    .await;
                while clipboard_rx.try_recv().is_ok() {}
                let _ = this.update_in(cx, |view, window, cx| {
                    view.capture_clipboard_now(window, cx);
                });
            }
        })
        .detach();

        cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = tray_rx.recv().await {
                let _ = this.update_in(cx, |view, window, cx| {
                    view.on_tray_event(event, window, cx);
                });
            }
        })
        .detach();

        view.capture_clipboard_now(window, cx);
        view
    }

    fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_input
            .update(cx, |state, cx| state.focus(window, cx));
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

    fn reload_hotkeys(&mut self, cx: &mut Context<Self>) {
        self.hotkeys.clear();
        self.hotkey_targets.clear();
        self.hotkey_errors.clear();

        let bindings = self.core.bindings();
        let mut launcher_binding = None;
        let mut entry_bindings = Vec::new();
        for binding in bindings {
            match &binding.target {
                HotkeyTarget::ToggleLauncher => launcher_binding = Some(binding),
                _ => entry_bindings.push(binding),
            }
        }

        if let Some(binding) = launcher_binding {
            let mut candidates = vec![binding.hotkey.clone()];
            for fallback in ["ctrl+space", "ctrl+alt+space"] {
                if let Some(hotkey) = Hotkey::parse(fallback) {
                    if !candidates.contains(&hotkey) {
                        candidates.push(hotkey);
                    }
                }
            }
            let mut registered = false;
            for candidate in candidates {
                match GlobalHotkey::register(&candidate, 0, self.hotkey_tx.clone()) {
                    Ok(handle) => {
                        if candidate != self.core.settings.launcher_hotkey {
                            self.core.settings.launcher_hotkey = candidate;
                            self.core.save();
                        }
                        self.hotkeys.push(handle);
                        self.hotkey_targets.insert(0, HotkeyTarget::ToggleLauncher);
                        registered = true;
                        break;
                    }
                    Err(error) => {
                        self.hotkey_errors
                            .push(format!("{}: {}", candidate.display(), error));
                    }
                }
            }
            if !registered {
                self.hotkey_errors
                    .push("Could not register the launcher hotkey".to_string());
            }
        }

        let mut next_event_id = 1u32;
        for binding in entry_bindings {
            let label = match &binding.target {
                HotkeyTarget::OpenEntry(preference_key) => {
                    let Some(entry) = self.core.entry_by_preference_key(preference_key) else {
                        continue;
                    };
                    if self.core.settings.is_entry_disabled(&entry) {
                        continue;
                    }
                    entry.name.clone()
                }
                HotkeyTarget::RunCommand(command_id) => {
                    let key = format!("cmd:{command_id}");
                    if self.core.settings.disabled_kinds.contains(&EntryKind::Command)
                        || self.core.settings.disabled_entries.contains(&key)
                    {
                        continue;
                    }
                    self.core
                        .command_by_id(command_id)
                        .map(|command| command.title)
                        .unwrap_or_else(|| command_id.clone())
                }
                HotkeyTarget::ToggleLauncher => continue,
            };
            let event_id = next_event_id;
            next_event_id += 1;
            match GlobalHotkey::register(&binding.hotkey, event_id, self.hotkey_tx.clone()) {
                Ok(handle) => {
                    self.hotkeys.push(handle);
                    self.hotkey_targets.insert(event_id, binding.target.clone());
                }
                Err(error) => {
                    self.hotkey_errors.push(format!(
                        "{} ({}): {}",
                        binding.hotkey.display(),
                        label,
                        error
                    ));
                }
            }
        }
        cx.notify();
    }

    fn on_hotkey_event(&mut self, event_id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.hotkey_targets.get(&event_id).cloned() else {
            return;
        };
        match target {
            HotkeyTarget::ToggleLauncher => {
                if self.visible && window.is_window_active() {
                    self.hide(window, cx);
                } else {
                    self.show(window, cx);
                }
            }
            HotkeyTarget::OpenEntry(preference_key) => {
                if let Some(entry) = self.core.entry_by_preference_key(&preference_key) {
                    let action = ActionCommand::OpenEntry(entry.id.clone());
                    let now = now_secs();
                    let effects = self.core.execute(&action, "", now);
                    self.apply_effects(effects, window, cx);
                }
            }
            HotkeyTarget::RunCommand(command_id) => {
                let action = ActionCommand::RunCommand(command_id);
                let now = now_secs();
                let effects = self.core.execute(&action, "", now);
                self.apply_effects(effects, window, cx);
            }
        }
    }

    fn on_tray_event(
        &mut self,
        event: platform::TrayEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tray_foreground =
            platform::take_tray_foreground().filter(|hwnd| Some(*hwnd) != self.hwnd);
        match event {
            platform::TrayEvent::Toggle => {
                if self.visible && window.is_window_active() {
                    self.hide(window, cx);
                } else {
                    if tray_foreground.is_some() {
                        self.previous_foreground = tray_foreground;
                    }
                    self.show(window, cx);
                }
            }
            platform::TrayEvent::Clipboard => {
                if tray_foreground.is_some() {
                    self.previous_foreground = tray_foreground;
                }
                self.open_clipboard_view(window, cx);
            }
            platform::TrayEvent::Settings => {
                self.open_settings_window(SettingsTab::General, window, cx);
            }
            platform::TrayEvent::Quit => {
                self.tray = None;
                cx.quit();
            }
        }
    }

    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let foreground = platform::foreground_window();
        if !platform::is_tray_foreground(foreground) {
            self.previous_foreground = foreground;
        }
        if let Some(hwnd) = self.hwnd {
            platform::show_window(hwnd);
        }
        window.activate_window();
        self.visible = true;
        self.has_been_active = true;
        self.action_panel = None;
        self.modal = None;
        self.clipboard_open = false;
        self.clipboard_filter_open = false;
        self.query.clear();
        self.search_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.set_placeholder("Search for apps and commands...", window, cx);
        });
        window.set_window_title("Mestlauch");
        self.selected = 0;
        self.refresh_results();
        self.focus_search(window, cx);
        cx.notify();
    }

    fn hide(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.visible = false;
        if let Some(hwnd) = self.hwnd {
            platform::hide_window(hwnd);
        }
        self.action_panel = None;
        self.modal = None;
        self.clipboard_filter_open = false;
        cx.notify();
    }

    fn apply_effects(
        &mut self,
        effects: Vec<Effect>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for effect in effects {
            match effect {
                Effect::OpenView(view) => match view {
                    CommandView::Settings(tab) => self.open_settings_window(tab, window, cx),
                    CommandView::Clipboard => self.open_clipboard_view(window, cx),
                },
                Effect::ClosePalette => {
                    if self.settings_window == Some(window.window_handle()) {
                        window.remove_window();
                    } else {
                        self.hide(window, cx);
                    }
                    return;
                }
                Effect::Quit => {
                    self.tray = None;
                    cx.quit();
                    return;
                }
                Effect::Toast(message) => self.show_toast(message, window, cx),
                Effect::RefreshHotkeys => self.reload_hotkeys(cx),
                Effect::RefreshEntries => {
                    self.refresh_results();
                    self.refresh_settings_entries();
                    cx.notify();
                }
                Effect::RefreshClipboard => {
                    self.refresh_clipboard_items();
                    cx.notify();
                }
                Effect::PasteIntoPrevious => {
                    let previous = self.previous_foreground;
                    self.hide(window, cx);
                    if let Err(error) = platform::paste_to_window(previous.unwrap_or(0)) {
                        eprintln!("mestlauch: failed to paste: {error}");
                    }
                    return;
                }
            }
        }
    }

    fn show_toast(&mut self, message: String, window: &mut Window, cx: &mut Context<Self>) {
        self.toast = Some((message, Instant::now()));
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = this.update_in(cx, |view, _, cx| {
                if view
                    .toast
                    .as_ref()
                    .map(|(_, at)| at.elapsed() >= Duration::from_millis(1800))
                    .unwrap_or(false)
                {
                    view.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn focus_settings(&self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(
            self.settings_tab,
            SettingsTab::Shortcuts | SettingsTab::Applications
        ) {
            self.settings_search_input
                .update(cx, |state, cx| state.focus(window, cx));
        } else if let Some(handle) = &self.settings_focus_handle {
            window.focus(handle, cx);
        } else {
            window.focus(&self.focus_handle, cx);
        }
    }

    fn focus_after_modal(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_window == Some(window.window_handle()) {
            self.focus_settings(window, cx);
        } else {
            self.focus_search(window, cx);
        }
    }

    fn open_settings_window(
        &mut self,
        tab: SettingsTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings_tab = tab;
        self.settings_query.clear();
        self.settings_search_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.settings_selected = 0;
        self.refresh_settings_entries();
        if self.visible {
            self.hide(window, cx);
        }
        if let Some(handle) = self.settings_window {
            if handle == window.window_handle() {
                self.focus_settings(window, cx);
                cx.notify();
                return;
            }
            let focus_input = self.settings_search_input.clone();
            let focus_handle = self.settings_focus_handle.clone();
            let tab = self.settings_tab;
            let result = handle.update(cx, |_, window, cx| {
                window.activate_window();
                if matches!(tab, SettingsTab::Shortcuts | SettingsTab::Applications) {
                    focus_input.update(cx, |state, cx| state.focus(window, cx));
                } else if let Some(handle) = focus_handle {
                    window.focus(&handle, cx);
                }
            });
            if result.is_ok() {
                cx.notify();
                return;
            }
            self.settings_window = None;
        }
        let palette = cx.entity();
        let settings = &self.core.settings;
        let width = sp(900.0);
        let height = sp(680.0);
        let (x, y) = cx
            .primary_display()
            .map(|display| {
                let bounds = display.visible_bounds();
                let x = bounds.origin.x + (bounds.size.width - width) / 2.0;
                let y = bounds.origin.y + (bounds.size.height - height) / 2.0;
                (x, y)
            })
            .unwrap_or((sp(100.0), sp(100.0)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: point(x, y),
                size: size(width, height),
            })),
            titlebar: Some(TitlebarOptions {
                title: Some("Mestlauch Settings".into()),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            window_background: if settings.background_material == BackgroundMaterial::None {
                WindowBackgroundAppearance::Opaque
            } else {
                WindowBackgroundAppearance::MicaBackdrop
            },
            is_resizable: true,
            is_minimizable: true,
            focus: true,
            show: true,
            window_min_size: Some(size(sp(720.0), sp(520.0))),
            ..Default::default()
        };
        let task = open_window(options, cx, move |window, cx| {
            cx.new(|cx| SettingsView::new(palette, window, cx))
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok((handle, _)) => {
                let _ = this.update(cx, |view, cx| {
                    view.settings_window = Some(handle);
                    cx.notify();
                });
            }
            Err(error) => eprintln!("mestlauch: failed to open settings window: {error}"),
        })
        .detach();
    }

    fn set_settings_tab(
        &mut self,
        tab: SettingsTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings_tab = tab;
        self.settings_query.clear();
        self.settings_search_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.settings_selected = 0;
        self.refresh_settings_entries();
        self.focus_settings(window, cx);
        cx.notify();
    }

    fn open_clipboard_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.visible {
            self.show(window, cx);
        }
        self.clipboard_open = true;
        self.clipboard_filter_open = false;
        self.action_panel = None;
        self.modal = None;
        self.query.clear();
        self.clipboard_filter = ClipboardFilter::All;
        self.search_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.set_placeholder("Type to filter entries...", window, cx);
        });
        window.set_window_title("Clipboard History");
        self.clipboard_selected = 0;
        self.refresh_clipboard_items();
        self.focus_search(window, cx);
        cx.notify();
    }

    fn close_clipboard_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clipboard_open = false;
        self.clipboard_filter_open = false;
        self.query.clear();
        self.search_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.set_placeholder("Search for apps and commands...", window, cx);
        });
        window.set_window_title("Mestlauch");
        self.selected = 0;
        self.refresh_results();
        self.focus_search(window, cx);
        cx.notify();
    }

    fn clipboard_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.clipboard_filter_open {
            self.clipboard_filter_open = false;
            cx.notify();
        } else if !self.query.is_empty() {
            self.query.clear();
            self.search_input
                .update(cx, |state, cx| state.set_value("", window, cx));
            self.clipboard_selected = 0;
            self.refresh_clipboard_items();
            cx.notify();
        } else {
            self.close_clipboard_view(window, cx);
        }
    }

    fn capture_clipboard_now(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.core.settings.clipboard_enabled {
            return;
        }
        if self
            .clipboard_suppress_until
            .map(|until| Instant::now() < until)
            .unwrap_or(false)
        {
            return;
        }
        let ignore_confidential = self.core.settings.clipboard_ignore_confidential;
        let payload = match platform::read_clipboard(ignore_confidential) {
            Ok(Some(payload)) => payload,
            Ok(None) => return,
            Err(error) => {
                eprintln!("mestlauch: failed to read clipboard: {error}");
                return;
            }
        };
        let source_app = platform::foreground_app_name();
        let now = now_secs();
        if self.core.capture_clipboard(payload, source_app, now) {
            if self.clipboard_open {
                self.refresh_clipboard_items();
            }
            cx.notify();
        }
    }

    fn refresh_clipboard_items(&mut self) {
        let selected_id = self
            .clipboard_items
            .get(self.clipboard_selected)
            .map(|item| item.id.clone());
        self.clipboard_items = self
            .core
            .clipboard
            .filtered(&self.query, self.clipboard_filter);
        if let Some(id) = selected_id {
            if let Some(index) = self
                .clipboard_items
                .iter()
                .position(|item| item.id == id)
            {
                self.clipboard_selected = index;
            } else if self.clipboard_items.is_empty() {
                self.clipboard_selected = 0;
            } else if self.clipboard_selected >= self.clipboard_items.len() {
                self.clipboard_selected = self.clipboard_items.len() - 1;
            }
        } else if self.clipboard_items.is_empty() {
            self.clipboard_selected = 0;
        } else if self.clipboard_selected >= self.clipboard_items.len() {
            self.clipboard_selected = self.clipboard_items.len() - 1;
        }
        self.clipboard_rows.clear();
        let pinned: Vec<usize> = self
            .clipboard_items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.pinned)
            .map(|(index, _)| index)
            .collect();
        let recent: Vec<usize> = self
            .clipboard_items
            .iter()
            .enumerate()
            .filter(|(_, item)| !item.pinned)
            .map(|(index, _)| index)
            .collect();
        if !pinned.is_empty() {
            self.clipboard_rows.push(ClipboardRow::Header { title: "Pinned" });
            for index in pinned {
                self.clipboard_rows.push(ClipboardRow::Item { index });
            }
        }
        if !recent.is_empty() {
            self.clipboard_rows
                .push(ClipboardRow::Header { title: "Most recent" });
            for index in recent {
                self.clipboard_rows.push(ClipboardRow::Item { index });
            }
        }
        self.load_clipboard_thumbs();
        self.load_clipboard_preview_image();
        if !self.clipboard_items.is_empty() {
            let row = self.clipboard_row_for_item(self.clipboard_selected);
            self.clipboard_scroll_handle.scroll_to_item(row);
        }
    }

    fn clipboard_row_for_item(&self, item_index: usize) -> usize {
        self.clipboard_rows
            .iter()
            .position(|row| matches!(row, ClipboardRow::Item { index } if *index == item_index))
            .unwrap_or(0)
    }

    fn load_clipboard_thumbs(&mut self) {
        for item in &self.clipboard_items {
            let Some(file) = item.thumb_file.as_deref() else {
                continue;
            };
            if self.clipboard_thumbs.contains_key(file) {
                continue;
            }
            if let Some(bytes) = crate::storage::load_clipboard_image(file) {
                self.clipboard_thumbs
                    .insert(file.to_string(), Arc::new(bytes));
            }
        }
    }

    fn load_clipboard_preview_image(&mut self) {
        let Some(item) = self.clipboard_items.get(self.clipboard_selected) else {
            self.clipboard_preview_image = None;
            return;
        };
        if item.kind != ClipboardKind::Image {
            self.clipboard_preview_image = None;
            return;
        }
        if self
            .clipboard_preview_image
            .as_ref()
            .map(|(id, _)| id == &item.id)
            .unwrap_or(false)
        {
            return;
        }
        let bytes = item
            .image_file
            .as_deref()
            .and_then(crate::storage::load_clipboard_image);
        self.clipboard_preview_image = bytes.map(|bytes| (item.id.clone(), Arc::new(bytes)));
    }

    fn clipboard_selected_item(&self) -> Option<ClipboardItem> {
        self.clipboard_items.get(self.clipboard_selected).cloned()
    }

    fn move_clipboard_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.clipboard_items.is_empty() {
            return;
        }
        let next = (self.clipboard_selected as isize + delta)
            .clamp(0, self.clipboard_items.len() as isize - 1) as usize;
        if next != self.clipboard_selected {
            self.clipboard_selected = next;
            self.load_clipboard_preview_image();
            let row = self.clipboard_row_for_item(next);
            self.clipboard_scroll_handle.scroll_to_item(row);
            cx.notify();
        }
    }

    fn set_clipboard_filter(&mut self, filter: ClipboardFilter, cx: &mut Context<Self>) {
        self.clipboard_filter = filter;
        self.clipboard_filter_open = false;
        self.clipboard_selected = 0;
        self.refresh_clipboard_items();
        cx.notify();
    }

    fn toggle_clipboard_filter_dropdown(&mut self, cx: &mut Context<Self>) {
        self.clipboard_filter_open = !self.clipboard_filter_open;
        if self.clipboard_filter_open {
            self.clipboard_filter_selected = ClipboardFilter::ALL
                .iter()
                .position(|filter| *filter == self.clipboard_filter)
                .unwrap_or(0);
        }
        cx.notify();
    }

    fn move_clipboard_filter_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = ClipboardFilter::ALL.len() as isize;
        let next = (self.clipboard_filter_selected as isize + delta).rem_euclid(count) as usize;
        if next != self.clipboard_filter_selected {
            self.clipboard_filter_selected = next;
            cx.notify();
        }
    }

    fn apply_clipboard_filter_selection(&mut self, cx: &mut Context<Self>) {
        let filter = ClipboardFilter::ALL
            .get(self.clipboard_filter_selected)
            .copied()
            .unwrap_or(ClipboardFilter::All);
        self.set_clipboard_filter(filter, cx);
    }

    fn confirm_clipboard_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.clipboard_selected_item() else {
            return;
        };
        let actions = self.core.clipboard_actions_for(&item);
        let Some(primary) = actions.into_iter().find(|action| action.primary) else {
            return;
        };
        self.execute_action(primary.command, window, cx);
    }

    fn copy_clipboard_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.clipboard_selected_item() else {
            return;
        };
        self.execute_action(ActionCommand::ClipboardCopy(item.id), window, cx);
    }

    fn paste_clipboard_plain(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.clipboard_selected_item() else {
            return;
        };
        self.execute_action(ActionCommand::ClipboardPastePlain(item.id), window, cx);
    }

    fn toggle_clipboard_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.clipboard_selected_item() else {
            return;
        };
        self.execute_action(ActionCommand::ClipboardTogglePin(item.id), window, cx);
    }

    fn delete_clipboard_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.clipboard_selected_item() else {
            return;
        };
        self.execute_action(ActionCommand::ClipboardDelete(item.id), window, cx);
    }

    fn clear_clipboard_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.execute_action(ActionCommand::ClipboardClearAll, window, cx);
    }

    fn open_clipboard_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.clipboard_selected_item() else {
            return;
        };
        self.execute_action(
            ActionCommand::ClipboardRename {
                id: item.id,
                name: String::new(),
            },
            window,
            cx,
        );
    }

    fn open_clipboard_action_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.clipboard_selected_item() else {
            return;
        };
        let actions = self.core.clipboard_actions_for(&item);
        let mut sections: Vec<ActionSection> = Vec::new();
        for action in actions {
            if let Some(section) = sections
                .iter_mut()
                .find(|section| section.title == action.section)
            {
                section.actions.push(action);
            } else {
                sections.push(ActionSection {
                    title: action.section.clone(),
                    actions: vec![action],
                });
            }
        }
        let thumb = item
            .thumb_file
            .as_deref()
            .and_then(|file| self.clipboard_thumbs.get(file).cloned());
        let entry = Entry::new(
            format!("clip:{}", item.id),
            item.display_title(),
            EntryKind::Command,
            item.icon(),
            EntryPayload::Command {
                command_id: String::new(),
            },
        )
        .subtitle(item.preview_text())
        .icon_png(thumb.map(|bytes| bytes.as_ref().clone()));
        self.action_panel = Some(ActionPanelState {
            entry,
            kind_label: item.kind_label().to_string(),
            levels: vec![ActionLevel {
                title: item.display_title(),
                sections,
            }],
            selected: 0,
            query: String::new(),
        });
        self.action_search_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.action_search_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    fn set_clipboard_enabled(
        &mut self,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.clipboard_enabled = enabled;
        self.core.save();
        if enabled {
            self.capture_clipboard_now(window, cx);
        }
        cx.notify();
    }

    fn set_clipboard_retention(&mut self, days: u32, cx: &mut Context<Self>) {
        self.core.settings.clipboard_retention_days = days;
        self.core.save();
        self.prune_clipboard_now(cx);
    }

    fn set_clipboard_max_items(&mut self, max_items: usize, cx: &mut Context<Self>) {
        self.core.settings.clipboard_max_items = max_items.clamp(10, 2000);
        self.core.save();
        self.prune_clipboard_now(cx);
    }

    fn prune_clipboard_now(&mut self, cx: &mut Context<Self>) {
        let removed = self.core.prune_clipboard_now(now_secs());
        if removed > 0 {
            self.refresh_clipboard_items();
        }
        cx.notify();
    }

    fn set_clipboard_capture_images(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.core.settings.clipboard_capture_images = enabled;
        self.core.save();
        cx.notify();
    }

    fn set_clipboard_ignore_confidential(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.core.settings.clipboard_ignore_confidential = enabled;
        self.core.save();
        cx.notify();
    }

    fn set_clipboard_prefer_plain_text(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.core.settings.clipboard_prefer_plain_text = enabled;
        self.core.save();
        cx.notify();
    }

    fn set_clipboard_primary_action(
        &mut self,
        action: ClipboardPrimaryAction,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.clipboard_primary_action = action;
        self.core.save();
        cx.notify();
    }

    fn add_ignored_app(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = self
            .clipboard_ignore_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if app.is_empty() {
            return;
        }
        if !self.core.settings.is_app_ignored(&app) {
            self.core.settings.clipboard_ignored_apps.push(app);
            self.core.save();
        }
        self.clipboard_ignore_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }

    fn remove_ignored_app(&mut self, app: &str, cx: &mut Context<Self>) {
        self.core
            .settings
            .clipboard_ignored_apps
            .retain(|ignored| !ignored.eq_ignore_ascii_case(app));
        self.core.save();
        cx.notify();
    }

    fn clear_clipboard_from_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.core.clear_clipboard();
        self.refresh_clipboard_items();
        self.show_toast(format!("Cleared {count} clipboard items"), window, cx);
        cx.notify();
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.flat_entries.is_empty() {
            return;
        }
        let next = (self.selected as isize + delta)
            .clamp(0, self.flat_entries.len() as isize - 1) as usize;
        if next != self.selected {
            self.selected = next;
            self.scroll_to_selected();
            cx.notify();
        }
    }

    fn move_action_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let next = {
            let Some(panel) = self.action_panel.as_mut() else {
                return;
            };
            let count = panel.flat_actions().len();
            if count == 0 {
                return;
            }
            let next = (panel.selected as isize + delta).clamp(0, count as isize - 1) as usize;
            if next == panel.selected {
                return;
            }
            panel.selected = next;
            next
        };
        let child_index = self.action_child_index(next);
        self.action_scroll_handle.scroll_to_item(child_index);
        cx.notify();
    }

    fn action_child_index(&self, action_index: usize) -> usize {
        let Some(panel) = self.action_panel.as_ref() else {
            return 0;
        };
        let mut child_index = 0usize;
        let mut seen_actions = 0usize;
        for section in panel.filtered_sections() {
            child_index += 1;
            for _ in &section.actions {
                if seen_actions == action_index {
                    return child_index;
                }
                seen_actions += 1;
                child_index += 1;
            }
        }
        child_index
    }

    fn move_settings_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.settings_entries.is_empty() {
            return;
        }
        let next = (self.settings_selected as isize + delta)
            .clamp(0, self.settings_entries.len() as isize - 1) as usize;
        if next != self.settings_selected {
            self.settings_selected = next;
            self.settings_scroll_handle.scroll_to_item(next);
            cx.notify();
        }
    }

    fn toggle_favorite_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(entry) = self
            .flat_entries
            .get(self.selected)
            .map(|ranked| ranked.entry.clone())
        {
            if !entry.is_query_driven() {
                let action = ActionCommand::ToggleFavorite {
                    preference_key: entry.preference_key,
                };
                let now = now_secs();
                let effects = self.core.execute(&action, &self.query, now);
                self.apply_effects(effects, window, cx);
            }
        }
    }

    fn reveal_selected_application(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(entry) = self
            .flat_entries
            .get(self.selected)
            .map(|ranked| ranked.entry.clone())
        {
            if let EntryPayload::Application { path } = entry.payload {
                let now = now_secs();
                let effects = self
                    .core
                    .execute(&ActionCommand::RevealPath(path), &self.query, now);
                self.apply_effects(effects, window, cx);
            }
        }
    }

    fn confirm_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self
            .flat_entries
            .get(self.selected)
            .map(|ranked| ranked.entry.clone())
        else {
            return;
        };
        let now = now_secs();
        let actions = self.core.actions_for(&entry, now);
        let Some(primary) = actions.into_iter().find(|action| action.primary) else {
            return;
        };
        self.execute_action(primary.command, window, cx);
    }

    fn confirm_settings_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.settings_entries.get(self.settings_selected).cloned() else {
            return;
        };
        let action = ActionCommand::OpenEntry(entry.id.clone());
        let now = now_secs();
        let effects = self.core.execute(&action, "", now);
        self.apply_effects(effects, window, cx);
    }

    fn open_action_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self
            .flat_entries
            .get(self.selected)
            .map(|ranked| ranked.entry.clone())
        else {
            return;
        };
        let now = now_secs();
        let actions = self.core.actions_for(&entry, now);
        let mut sections: Vec<ActionSection> = Vec::new();
        for action in actions {
            if let Some(section) = sections
                .iter_mut()
                .find(|section| section.title == action.section)
            {
                section.actions.push(action);
            } else {
                sections.push(ActionSection {
                    title: action.section.clone(),
                    actions: vec![action],
                });
            }
        }
        self.action_panel = Some(ActionPanelState {
            entry: entry.clone(),
            kind_label: entry.kind.descriptor().label.to_string(),
            levels: vec![ActionLevel {
                title: entry.name.clone(),
                sections,
            }],
            selected: 0,
            query: String::new(),
        });
        self.action_search_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.action_search_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    fn close_action_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.action_panel = None;
        self.focus_search(window, cx);
        cx.notify();
    }

    fn action_panel_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.action_panel.as_mut() else {
            return;
        };
        if panel.levels.len() > 1 {
            panel.levels.pop();
            panel.selected = 0;
            panel.query.clear();
            self.action_search_input
                .update(cx, |state, cx| state.set_value("", window, cx));
            self.action_search_input
                .update(cx, |state, cx| state.focus(window, cx));
            cx.notify();
        } else {
            self.close_action_panel(window, cx);
        }
    }

    fn confirm_action_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let action = {
            let Some(panel) = self.action_panel.as_mut() else {
                return;
            };
            let actions = panel.flat_actions();
            let Some(action) = actions.get(panel.selected).cloned() else {
                return;
            };
            if !action.children.is_empty() {
                let mut sections: Vec<ActionSection> = Vec::new();
                for child in action.children {
                    if let Some(section) = sections
                        .iter_mut()
                        .find(|section| section.title == child.section)
                    {
                        section.actions.push(child);
                    } else {
                        sections.push(ActionSection {
                            title: child.section.clone(),
                            actions: vec![child],
                        });
                    }
                }
                panel.levels.push(ActionLevel {
                    title: action.title.clone(),
                    sections,
                });
                panel.selected = 0;
                panel.query.clear();
                self.action_search_input
                    .update(cx, |state, cx| state.set_value("", window, cx));
                self.action_search_input
                    .update(cx, |state, cx| state.focus(window, cx));
                cx.notify();
                return;
            }
            action
        };
        self.execute_action(action.command, window, cx);
        if self.clipboard_open && self.modal.is_none() {
            self.action_panel = None;
            self.focus_search(window, cx);
            cx.notify();
        }
    }

    fn execute_action(
        &mut self,
        action: ActionCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            ActionCommand::SetHotkey {
                preference_key,
                title,
            } => {
                self.action_panel = None;
                self.modal = Some(ModalState::HotkeyRecorder {
                    target: HotkeyTarget::OpenEntry(preference_key),
                    title,
                    conflict: None,
                });
                cx.notify();
            }
            ActionCommand::SetAlias {
                preference_key,
                title,
            } => {
                self.action_panel = None;
                let existing = self
                    .core
                    .settings
                    .aliases
                    .get(&preference_key)
                    .cloned()
                    .unwrap_or_default();
                self.alias_input
                    .update(cx, |state, cx| state.set_value(existing, window, cx));
                self.alias_input
                    .update(cx, |state, cx| state.focus(window, cx));
                self.modal = Some(ModalState::AliasInput {
                    preference_key,
                    title,
                });
                cx.notify();
            }
            ActionCommand::ClipboardRename { id, name } if name.is_empty() => {
                self.action_panel = None;
                let title = self
                    .core
                    .clipboard
                    .get(&id)
                    .map(|item| item.display_title())
                    .unwrap_or_default();
                let existing = self
                    .core
                    .clipboard
                    .get(&id)
                    .and_then(|item| item.custom_name.clone())
                    .unwrap_or_default();
                self.clipboard_rename_input
                    .update(cx, |state, cx| state.set_value(existing, window, cx));
                self.clipboard_rename_input
                    .update(cx, |state, cx| state.focus(window, cx));
                self.modal = Some(ModalState::ClipboardRename { id, title });
                cx.notify();
            }
            other => {
                if matches!(
                    other,
                    ActionCommand::ClipboardPaste(_)
                        | ActionCommand::ClipboardCopy(_)
                        | ActionCommand::ClipboardPastePlain(_)
                ) {
                    self.clipboard_suppress_until =
                        Some(Instant::now() + Duration::from_millis(600));
                }
                let now = now_secs();
                let effects = self.core.execute(&other, &self.query, now);
                self.apply_effects(effects, window, cx);
            }
        }
    }

    fn open_launcher_hotkey_recorder(&mut self, cx: &mut Context<Self>) {
        self.modal = Some(ModalState::HotkeyRecorder {
            target: HotkeyTarget::ToggleLauncher,
            title: "Open Launcher".to_string(),
            conflict: None,
        });
        cx.notify();
    }

    fn set_kind_enabled(&mut self, kind: EntryKind, enabled: bool, cx: &mut Context<Self>) {
        if enabled {
            self.core.settings.disabled_kinds.remove(&kind);
        } else {
            self.core.settings.disabled_kinds.insert(kind);
        }
        self.core.save();
        self.reload_hotkeys(cx);
        self.refresh_results();
        self.refresh_settings_entries();
        cx.notify();
    }

    fn set_ui_scale(&mut self, scale: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.core.settings.ui_scale = scale.clamp(0.7, 1.5);
        self.core.save();
        self.apply_appearance(window, cx);
    }

    fn set_font_size(&mut self, size: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.core.settings.font_size = size.clamp(10.0, 24.0);
        self.core.save();
        self.apply_appearance(window, cx);
    }

    fn set_font_weight(&mut self, weight: u16, window: &mut Window, cx: &mut Context<Self>) {
        self.core.settings.font_weight = weight.clamp(100, 900);
        self.core.save();
        self.apply_appearance(window, cx);
    }

    fn set_font_family(&mut self, family: String, window: &mut Window, cx: &mut Context<Self>) {
        let family = if family.trim().is_empty() {
            "Segoe UI".to_string()
        } else {
            family.trim().to_string()
        };
        self.core.settings.font_family = family.clone();
        self.core.save();
        self.font_family_input
            .update(cx, |state, cx| state.set_value(family, window, cx));
        self.apply_appearance(window, cx);
    }

    fn set_background_material(
        &mut self,
        material: BackgroundMaterial,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.background_material = material;
        self.core.save();
        self.apply_appearance(window, cx);
    }

    fn set_background_opacity(
        &mut self,
        opacity: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.background_opacity = opacity.clamp(0.3, 1.0);
        self.core.save();
        self.apply_appearance(window, cx);
    }

    fn apply_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = &self.core.settings;
        set_ui_scale(settings.ui_scale);
        let opacity = if settings.background_material == BackgroundMaterial::None {
            1.0
        } else {
            settings.background_opacity
        };
        set_global_background_opacity(opacity);
        let rem = settings.font_size * settings.ui_scale;
        let material = settings.background_material;
        let background = if material == BackgroundMaterial::None {
            WindowBackgroundAppearance::Opaque
        } else {
            WindowBackgroundAppearance::MicaBackdrop
        };
        let apply = |window: &mut Window, resize_palette: bool| {
            window.set_rem_size(px(rem));
            window.set_background_appearance(background);
            if let Some(hwnd) = platform::window_hwnd(window) {
                platform::apply_window_effects(hwnd, material);
            }
            if resize_palette {
                window.resize(size(sp(860.0), sp(600.0)));
            }
        };
        let current = window.window_handle();
        apply(window, current == self.window_handle);
        if self.window_handle != current {
            let _ = self
                .window_handle
                .update(cx, |_, window, _| apply(window, true));
        }
        if let Some(handle) = self.settings_window {
            if handle != current {
                let _ = handle.update(cx, |_, window, _| apply(window, false));
            }
        }
        cx.notify();
    }

    fn handle_modal_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let Some(modal) = self.modal.clone() else {
            return;
        };
        match modal {
            ModalState::HotkeyRecorder {
                target,
                title,
                conflict: _,
            } => {
                if key == "escape" {
                    self.modal = None;
                    cx.stop_propagation();
                    window.prevent_default();
                    cx.notify();
                    return;
                }
                if key == "backspace" || key == "delete" {
                    match &target {
                        HotkeyTarget::ToggleLauncher => {}
                        HotkeyTarget::OpenEntry(preference_key) => {
                            self.core.settings.entry_hotkeys.remove(preference_key);
                            self.core
                                .settings
                                .cleared_hotkeys
                                .insert(preference_key.clone());
                            self.core.save();
                        }
                        HotkeyTarget::RunCommand(id) => {
                            let key = format!("cmd:{id}");
                            self.core.settings.entry_hotkeys.remove(&key);
                            self.core.settings.cleared_hotkeys.insert(key);
                            self.core.save();
                        }
                    }
                    self.modal = None;
                    self.reload_hotkeys(cx);
                    cx.stop_propagation();
                    window.prevent_default();
                    cx.notify();
                    return;
                }
                if is_modifier_key(key) {
                    cx.stop_propagation();
                    window.prevent_default();
                    return;
                }
                let hotkey_modifiers = HotkeyModifiers {
                    ctrl: modifiers.control,
                    alt: modifiers.alt,
                    shift: modifiers.shift,
                    win: modifiers.platform,
                };
                if let Some(hotkey) = Hotkey::new(hotkey_modifiers, key) {
                    if hotkey.is_valid_global() {
                        if let Some(conflict_title) = self.core.conflict_for(&hotkey, &target) {
                            self.modal = Some(ModalState::HotkeyRecorder {
                                target,
                                title,
                                conflict: Some(format!("Conflicts with {conflict_title}")),
                            });
                        } else {
                            match &target {
                                HotkeyTarget::ToggleLauncher => {
                                    self.core.set_launcher_hotkey(hotkey.clone());
                                }
                                HotkeyTarget::OpenEntry(preference_key) => {
                                    self.core.set_hotkey(preference_key, hotkey.clone());
                                }
                                HotkeyTarget::RunCommand(id) => {
                                    self.core
                                        .set_hotkey(&format!("cmd:{id}"), hotkey.clone());
                                }
                            }
                            self.modal = None;
                            self.reload_hotkeys(cx);
                            self.show_toast(
                                format!("Hotkey set to {}", hotkey.display()),
                                window,
                                cx,
                            );
                        }
                    }
                }
                cx.stop_propagation();
                window.prevent_default();
                cx.notify();
                return;
            }
            ModalState::AliasInput { preference_key, .. } => {
                if key == "escape" {
                    self.modal = None;
                    self.focus_after_modal(window, cx);
                    cx.stop_propagation();
                    window.prevent_default();
                    cx.notify();
                    return;
                }
                if key == "enter" && !modifiers.modified() {
                    let alias = self.alias_input.read(cx).value().to_string();
                    self.core.set_alias(&preference_key, &alias);
                    self.modal = None;
                    self.refresh_settings_entries();
                    self.focus_after_modal(window, cx);
                    self.show_toast("Alias saved".to_string(), window, cx);
                    cx.stop_propagation();
                    window.prevent_default();
                    cx.notify();
                    return;
                }
                return;
            }
            ModalState::ClipboardRename { id, .. } => {
                if key == "escape" {
                    self.modal = None;
                    self.focus_after_modal(window, cx);
                    cx.stop_propagation();
                    window.prevent_default();
                    cx.notify();
                    return;
                }
                if key == "enter" && !modifiers.modified() {
                    let name = self.clipboard_rename_input.read(cx).value().to_string();
                    self.modal = None;
                    let now = now_secs();
                    let effects = self
                        .core
                        .execute(&ActionCommand::ClipboardRename { id, name }, "", now);
                    self.apply_effects(effects, window, cx);
                    self.focus_after_modal(window, cx);
                    cx.stop_propagation();
                    window.prevent_default();
                    cx.notify();
                    return;
                }
                return;
            }
        }
    }

    fn on_settings_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;

        if self.modal.is_some() {
            self.handle_modal_key(event, window, cx);
            return;
        }

        match key {
            "escape" => {
                window.remove_window();
                cx.stop_propagation();
                window.prevent_default();
            }
            "w" if modifiers.control => {
                window.remove_window();
                cx.stop_propagation();
                window.prevent_default();
            }
            "up" if matches!(
                self.settings_tab,
                SettingsTab::Shortcuts | SettingsTab::Applications
            ) =>
            {
                self.move_settings_selection(-1, cx);
                cx.stop_propagation();
                window.prevent_default();
            }
            "down" if matches!(
                self.settings_tab,
                SettingsTab::Shortcuts | SettingsTab::Applications
            ) =>
            {
                self.move_settings_selection(1, cx);
                cx.stop_propagation();
                window.prevent_default();
            }
            "enter"
                if !modifiers.modified()
                    && matches!(
                        self.settings_tab,
                        SettingsTab::Shortcuts | SettingsTab::Applications
                    ) =>
            {
                self.confirm_settings_selection(window, cx);
                cx.stop_propagation();
                window.prevent_default();
            }
            _ => {}
        }
    }

    fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;

        if self.key_intercepted {
            self.key_intercepted = false;
            return;
        }

        if self.modal.is_some() {
            self.handle_modal_key(event, window, cx);
            return;
        }

        if self.action_panel.is_some() {
            match key {
                "escape" => {
                    self.action_panel_back(window, cx);
                    cx.stop_propagation();
                    window.prevent_default();
                    cx.notify();
                }
                "up" => {
                    self.move_action_selection(-1, cx);
                    cx.stop_propagation();
                    window.prevent_default();
                }
                "down" => {
                    self.move_action_selection(1, cx);
                    cx.stop_propagation();
                    window.prevent_default();
                }
                "enter" if !modifiers.modified() => {
                    self.confirm_action_panel(window, cx);
                    cx.stop_propagation();
                    window.prevent_default();
                }
                "k" if modifiers.control => {
                    self.close_action_panel(window, cx);
                    cx.stop_propagation();
                    window.prevent_default();
                }
                _ => {}
            }
            return;
        }

        if self.clipboard_open {
            return;
        }

        match key {
            "escape" => {
                if !self.query.is_empty() {
                    self.query.clear();
                    self.search_input
                        .update(cx, |state, cx| state.set_value("", window, cx));
                    self.selected = 0;
                    self.refresh_results();
                    cx.notify();
                } else {
                    self.hide(window, cx);
                }
                cx.stop_propagation();
                window.prevent_default();
            }
            "up" => {
                self.move_selection(-1, cx);
                cx.stop_propagation();
                window.prevent_default();
            }
            "down" => {
                self.move_selection(1, cx);
                cx.stop_propagation();
                window.prevent_default();
            }
            "enter" if !modifiers.modified() => {
                self.confirm_selected(window, cx);
                cx.stop_propagation();
                window.prevent_default();
            }
            "k" if modifiers.control => {
                self.open_action_panel(window, cx);
                cx.stop_propagation();
                window.prevent_default();
            }
            "f" if modifiers.control => {
                if let Some(entry) = self
                    .flat_entries
                    .get(self.selected)
                    .map(|ranked| ranked.entry.clone())
                {
                    if !entry.is_query_driven() {
                        let action = ActionCommand::ToggleFavorite {
                            preference_key: entry.preference_key,
                        };
                        let now = now_secs();
                        let effects = self.core.execute(&action, &self.query, now);
                        self.apply_effects(effects, window, cx);
                    }
                }
                cx.stop_propagation();
                window.prevent_default();
            }
            "," if modifiers.control => {
                self.open_settings_window(SettingsTab::General, window, cx);
                cx.stop_propagation();
                window.prevent_default();
            }
            "o" if modifiers.control && modifiers.shift => {
                if let Some(entry) = self
                    .flat_entries
                    .get(self.selected)
                    .map(|ranked| ranked.entry.clone())
                {
                    if let EntryPayload::Application { path } = entry.payload {
                        let now = now_secs();
                        let effects = self
                            .core
                            .execute(&ActionCommand::RevealPath(path), &self.query, now);
                        self.apply_effects(effects, window, cx);
                    }
                }
                cx.stop_propagation();
                window.prevent_default();
            }
            _ => {}
        }
    }

    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.clipboard_open {
            return self.render_clipboard_header(cx);
        }
        let theme = PaletteTheme::dark();
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(theme.window_border)
            .child(inline_icon(IconName::Search, theme.muted))
            .child(
                Input::new(&self.search_input)
                    .appearance(false)
                    .cleanable(false)
                    .flex_1(),
            )
            .into_any_element()
    }

    fn render_settings_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let mut tabs = h_flex().gap_1();
        for (index, tab) in SettingsTab::ALL.iter().copied().enumerate() {
            let active = tab == self.settings_tab;
            tabs = tabs.child(
                h_flex()
                    .id(("settings-tab", index))
                    .items_center()
                    .gap_1p5()
                    .px_3()
                    .py_1p5()
                    .whitespace_nowrap()
                    .flex_shrink_0()
                    .rounded_full()
                    .cursor_pointer()
                    .text_xs()
                    .font_medium()
                    .when(active, |this| {
                        this.bg(theme.row_selected).text_color(theme.foreground)
                    })
                    .when(!active, |this| {
                        this.text_color(theme.muted)
                            .hover(|style| style.bg(theme.row_hover).text_color(theme.foreground))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.set_settings_tab(tab, window, cx);
                    }))
                    .child(inline_core_icon(
                        tab.icon(),
                        if active { theme.foreground } else { theme.muted },
                    ))
                    .child(tab.title()),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap_3()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(theme.window_border)
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Label::new("Settings")
                            .text_lg()
                            .font_semibold()
                            .text_color(theme.foreground),
                    ),
            )
            .child(tabs)
            .into_any_element()
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.clipboard_open {
            return self.render_clipboard_body(cx);
        }
        let results = self.render_results(cx);
        let mut body = div()
            .relative()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(results);
        if self.action_panel.is_some() {
            body = body.child(self.render_action_panel(cx));
        }
        body.into_any_element()
    }

    fn render_results(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        if self.rows.is_empty() {
            return v_flex()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .gap_2()
                .p_4()
                .child(inline_icon(IconName::Search, theme.subtle))
                .child(
                    Label::new("No results")
                        .text_sm()
                        .text_color(theme.muted),
                )
                .into_any_element();
        }
        let mut children: Vec<AnyElement> = Vec::new();
        for row in &self.rows {
            match row {
                PaletteRow::Header { title } => {
                    children.push(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .px_2()
                            .pt_3()
                            .pb_1()
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .child(inline_icon(section_icon(title), theme.muted))
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(theme.muted)
                                    .child(*title),
                            )
                            .into_any_element(),
                    );
                }
                PaletteRow::Entry { entry_index } => {
                    children.push(self.render_entry_row(*entry_index, cx));
                }
            }
        }
        div()
            .id("results-list")
            .flex()
            .flex_col()
            .px_3()
            .pb(sp(80.))
            .gap_0p5()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll_handle)
            .children(children)
            .into_any_element()
    }

    fn render_entry_row(&self, entry_index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(ranked) = self.flat_entries.get(entry_index) else {
            return div().into_any_element();
        };
        let entry = &ranked.entry;
        let selected = entry_index == self.selected;
        let theme = PaletteTheme::dark();
        let alias = self
            .core
            .settings
            .aliases
            .get(&entry.preference_key)
            .cloned();
        let hotkey = self
            .core
            .settings
            .entry_hotkeys
            .get(&entry.preference_key)
            .map(|hotkey| hotkey.display());
        let favorite = self.core.settings.is_favorite(&entry.preference_key);

        let mut row = div()
            .id(("entry-row", entry_index))
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .h(sp(ROW_HEIGHT))
            .px_2()
            .whitespace_nowrap()
            .flex_shrink_0()
            .rounded(sp(RADIUS_MD))
            .cursor_pointer()
            .when(selected, |this| this.bg(theme.row_selected))
            .hover(|style| style.bg(theme.row_hover))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.selected = entry_index;
                this.confirm_selected(window, cx);
            }))
            .child(entry_icon(entry, &theme))
            .child(
                Label::new(entry.name.clone())
                    .text_sm()
                    .text_color(theme.foreground)
                    .flex_1()
                    .min_w_0()
                    .truncate(),
            );

        if favorite {
            row = row.child(inline_icon(IconName::Star, theme.warning));
        }
        if let Some(alias) = alias {
            row = row.child(
                div()
                    .px_1p5()
                    .py_0p5()
                    .rounded(sp(RADIUS_SM))
                    .whitespace_nowrap()
                    .flex_shrink_0()
                    .bg(theme.accent_soft)
                    .text_xs()
                    .text_color(theme.accent)
                    .child(alias),
            );
        }
        if let Some(hotkey) = hotkey {
            row = row.child(kbd_chip(hotkey, &theme));
        }
        row = row.child(
            Label::new(entry.kind.descriptor().label)
                .text_xs()
                .text_color(theme.subtle)
                .whitespace_nowrap()
                .flex_shrink_0(),
        );
        row.into_any_element()
    }

    fn render_action_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(panel) = self.action_panel.as_ref() else {
            return div().into_any_element();
        };
        let theme = PaletteTheme::dark();
        let sections = panel.filtered_sections();
        let mut action_index = 0usize;
        let mut children: Vec<AnyElement> = Vec::new();
        for section in sections {
            children.push(
                h_flex()
                    .items_center()
                    .gap_1p5()
                    .px_2()
                    .pt_2()
                    .pb_1()
                    .whitespace_nowrap()
                    .flex_shrink_0()
                    .child(inline_core_icon(
                        action_section_icon(&section.title),
                        theme.muted,
                    ))
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(theme.muted)
                            .child(section.title),
                    )
                    .into_any_element(),
            );
            for action in section.actions {
                let index = action_index;
                action_index += 1;
                let selected = index == panel.selected;
                let has_children = !action.children.is_empty();
                let danger = action.dangerous;
                let selected_bg = if danger {
                    theme.danger_soft
                } else {
                    theme.row_selected
                };
                let hover_bg = if danger {
                    theme.danger_soft
                } else {
                    theme.row_hover
                };
                let title_color = if danger {
                    theme.danger
                } else {
                    theme.foreground
                };
                let icon_color = if danger { theme.danger } else { theme.muted };
                let icon_bg = if danger {
                    theme.danger_soft
                } else {
                    theme.tile_bg
                };
                children.push(
                    div()
                        .id(("action-row", index))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .h(sp(ROW_HEIGHT))
                        .px_2()
                        .whitespace_nowrap()
                        .flex_shrink_0()
                        .rounded(sp(RADIUS_MD))
                        .cursor_pointer()
                        .when(selected, |this| this.bg(selected_bg))
                        .hover(|style| style.bg(hover_bg))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Some(panel) = this.action_panel.as_mut() {
                                panel.selected = index;
                            }
                            this.confirm_action_panel(window, cx);
                        }))
                        .child(icon_tile(action.icon, icon_color, icon_bg))
                        .child(
                            Label::new(action.title.clone())
                                .text_sm()
                                .text_color(title_color)
                                .flex_1()
                                .min_w_0()
                                .truncate(),
                        )
                        .when_some(action.shortcut.clone(), |this, shortcut| {
                            this.child(kbd_chip(shortcut, &theme))
                        })
                        .when(has_children, |this| {
                            this.child(inline_icon(IconName::ChevronRight, theme.muted))
                        })
                        .into_any_element(),
                );
            }
        }
        if action_index == 0 {
            children.push(
                div()
                    .p_3()
                    .text_sm()
                    .text_color(theme.muted)
                    .child("No matching actions")
                    .into_any_element(),
            );
        }

        div()
            .absolute()
            .right_4()
            .bottom(sp(64.))
            .w(sp(320.))
            .max_h(sp(360.))
            .flex()
            .flex_col()
            .rounded(sp(RADIUS_LG))
            .bg(theme.panel_bg)
            .border_1()
            .border_color(theme.window_border)
            .shadow_lg()
            .overflow_hidden()
            .child(
                v_flex()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(theme.window_border)
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .flex_1()
                                    .min_w_0()
                                    .child(entry_icon(&panel.entry, &theme))
                                    .child(
                                        Label::new(panel.current_level().title.clone())
                                            .text_sm()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .flex_1()
                                            .min_w_0(),
                                    ),
                            )
                            .child(
                                Label::new(panel.kind_label.clone())
                                    .text_xs()
                                    .text_color(theme.muted),
                            ),
                    )
                    .child(search_box(&self.action_search_input, &theme)),
            )
            .child(
                div()
                    .id("action-list")
                    .flex()
                    .flex_col()
                    .px_1()
                    .py_1()
                    .gap_0p5()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.action_scroll_handle)
                    .children(children),
            )
            .child(
                h_flex()
                    .px_3()
                    .py_2()
                    .gap_3()
                    .whitespace_nowrap()
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(theme.window_border)
                    .text_xs()
                    .text_color(theme.muted)
                    .child("Enter to run")
                    .child("Esc to close"),
            )
            .into_any_element()
    }

    fn render_settings_body(&self, cx: &mut Context<Self>) -> AnyElement {
        match self.settings_tab {
            SettingsTab::General => self.render_settings_general(cx),
            SettingsTab::Clipboard => self.render_settings_clipboard(cx),
            SettingsTab::Shortcuts => self.render_settings_shortcuts(cx),
            SettingsTab::Applications => self.render_settings_applications(cx),
            SettingsTab::About => self.render_settings_about(cx),
        }
    }

    fn render_settings_general(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let launcher_hotkey = self.core.settings.launcher_hotkey.display();
        let apps_enabled = !self
            .core
            .settings
            .disabled_kinds
            .contains(&EntryKind::Application);
        let commands_enabled = !self
            .core
            .settings
            .disabled_kinds
            .contains(&EntryKind::Command);
        let system_enabled = !self
            .core
            .settings
            .disabled_kinds
            .contains(&EntryKind::SystemAction);
        let settings_path = crate::storage::settings_path().display().to_string();

        let mut content = v_flex()
            .id("settings-general")
            .flex_1()
            .min_h_0()
            .px_4()
            .py_3()
            .gap_4()
            .overflow_y_scroll();
        content = content.child(
            v_flex()
                .gap_2()
                .flex_shrink_0()
                .child(section_heading(CoreIcon::Rocket, "Launcher", &theme))
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .p_3()
                        .rounded(sp(RADIUS_MD))
                        .bg(theme.search_bg)
                        .border_1()
                        .border_color(theme.window_border)
                        .child(
                            h_flex()
                                .items_center()
                                .gap_3()
                                .flex_1()
                                .min_w_0()
                                .child(icon_tile(
                                    CoreIcon::Keyboard,
                                    theme.accent,
                                    theme.accent_soft,
                                ))
                                .child(
                                    v_flex()
                                        .gap_0p5()
                                        .child(
                                            Label::new("Open Mestlauch")
                                                .text_sm()
                                                .text_color(theme.foreground),
                                        )
                                        .child(
                                            Label::new(
                                                "Global shortcut that shows or hides the launcher",
                                            )
                                            .text_xs()
                                            .text_color(theme.muted),
                                        ),
                                ),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(kbd_chip(launcher_hotkey, &theme))
                                .child(
                                    Button::new("record-launcher-hotkey")
                                        .small()
                                        .whitespace_nowrap()
                                        .flex_shrink_0()
                                        .icon(IconName::Pencil)
                                        .label("Record")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.open_launcher_hotkey_recorder(cx);
                                        })),
                                ),
                        ),
                ),
        );
        let mut scale_chips = h_flex().gap_1p5().flex_wrap();
        for (index, scale) in [0.8f32, 0.9, 1.0, 1.1, 1.2, 1.3].into_iter().enumerate() {
            let selected = (self.core.settings.ui_scale - scale).abs() < 0.01;
            scale_chips = scale_chips.child(option_chip(
                ("scale-chip", index),
                format!("{}%", (scale * 100.0).round() as i32),
                selected,
                &theme,
                cx.listener(move |this, _, window, cx| {
                    this.set_ui_scale(scale, window, cx);
                }),
            ));
        }
        let mut size_chips = h_flex().gap_1p5().flex_wrap();
        for (index, size) in [12.0f32, 13.0, 14.0, 15.0, 16.0, 18.0, 20.0]
            .into_iter()
            .enumerate()
        {
            let selected = (self.core.settings.font_size - size).abs() < 0.01;
            size_chips = size_chips.child(option_chip(
                ("font-size-chip", index),
                format!("{}", size as i32),
                selected,
                &theme,
                cx.listener(move |this, _, window, cx| {
                    this.set_font_size(size, window, cx);
                }),
            ));
        }
        let mut weight_chips = h_flex().gap_1p5().flex_wrap();
        for (index, (label, weight)) in [
            ("Regular", 400u16),
            ("Medium", 500),
            ("Semibold", 600),
            ("Bold", 700),
        ]
        .into_iter()
        .enumerate()
        {
            let selected = self.core.settings.font_weight == weight;
            weight_chips = weight_chips.child(option_chip(
                ("font-weight-chip", index),
                label,
                selected,
                &theme,
                cx.listener(move |this, _, window, cx| {
                    this.set_font_weight(weight, window, cx);
                }),
            ));
        }
        let mut family_chips = h_flex().gap_1p5().flex_wrap();
        for (index, family) in [
            "Segoe UI",
            "Inter",
            "Arial",
            "Consolas",
            "Cascadia Code",
            "JetBrains Mono",
        ]
        .into_iter()
        .enumerate()
        {
            let selected = self
                .core
                .settings
                .font_family
                .eq_ignore_ascii_case(family);
            family_chips = family_chips.child(option_chip(
                ("font-family-chip", index),
                family,
                selected,
                &theme,
                cx.listener(move |this, _, window, cx| {
                    this.set_font_family(family.to_string(), window, cx);
                }),
            ));
        }
        let mut material_chips = h_flex().gap_1p5().flex_wrap();
        for (index, material) in BackgroundMaterial::ALL.into_iter().enumerate() {
            let selected = self.core.settings.background_material == material;
            material_chips = material_chips.child(option_chip(
                ("background-material-chip", index),
                material.label(),
                selected,
                &theme,
                cx.listener(move |this, _, window, cx| {
                    this.set_background_material(material, window, cx);
                }),
            ));
        }
        let mut opacity_chips = h_flex().gap_1p5().flex_wrap();
        for (index, opacity) in [0.4f32, 0.55, 0.7, 0.85, 1.0].into_iter().enumerate() {
            let selected = (self.core.settings.background_opacity - opacity).abs() < 0.01;
            opacity_chips = opacity_chips.child(option_chip(
                ("background-opacity-chip", index),
                format!("{}%", (opacity * 100.0).round() as i32),
                selected,
                &theme,
                cx.listener(move |this, _, window, cx| {
                    this.set_background_opacity(opacity, window, cx);
                }),
            ));
        }
        content = content.child(
            v_flex()
                .gap_2()
                .flex_shrink_0()
                .child(section_heading(CoreIcon::Sliders, "Appearance", &theme))
                .child(
                    v_flex()
                        .gap_4()
                        .p_3()
                        .rounded(sp(RADIUS_MD))
                        .bg(theme.search_bg)
                        .border_1()
                        .border_color(theme.window_border)
                        .child(
                            v_flex()
                                .gap_1p5()
                                .child(
                                    Label::new("Interface scale")
                                        .text_sm()
                                        .text_color(theme.foreground),
                                )
                                .child(
                                    Label::new("Scale the entire launcher layout and text")
                                        .text_xs()
                                        .text_color(theme.muted),
                                )
                                .child(scale_chips),
                        )
                        .child(
                            v_flex()
                                .gap_1p5()
                                .child(
                                    Label::new("Font size")
                                        .text_sm()
                                        .text_color(theme.foreground),
                                )
                                .child(
                                    Label::new("Base text size in logical pixels")
                                        .text_xs()
                                        .text_color(theme.muted),
                                )
                                .child(size_chips),
                        )
                        .child(
                            v_flex()
                                .gap_1p5()
                                .child(
                                    Label::new("Font weight")
                                        .text_sm()
                                        .text_color(theme.foreground),
                                )
                                .child(
                                    Label::new("Weight used for body text")
                                        .text_xs()
                                        .text_color(theme.muted),
                                )
                                .child(weight_chips),
                        )
                        .child(
                            v_flex()
                                .gap_1p5()
                                .child(
                                    Label::new("Font family")
                                        .text_sm()
                                        .text_color(theme.foreground),
                                )
                                .child(
                                    Label::new(
                                        "Type a font family and press Enter, or pick a preset",
                                    )
                                    .text_xs()
                                    .text_color(theme.muted),
                                )
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .child(
                                                    Input::new(&self.font_family_input)
                                                        .cleanable(false),
                                                ),
                                        )
                                        .child(
                                            Button::new("apply-font-family")
                                                .small()
                                                .whitespace_nowrap()
                                                .flex_shrink_0()
                                                .label("Apply")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    let family = this
                                                        .font_family_input
                                                        .read(cx)
                                                        .value()
                                                        .trim()
                                                        .to_string();
                                                    this.set_font_family(family, window, cx);
                                                })),
                                        ),
                                )
                                .child(family_chips),
                        )
                        .child(
                            v_flex()
                                .gap_1p5()
                                .child(
                                    Label::new("Background material")
                                        .text_sm()
                                        .text_color(theme.foreground),
                                )
                                .child(
                                    Label::new("Window backdrop material")
                                        .text_xs()
                                        .text_color(theme.muted),
                                )
                                .child(material_chips),
                        )
                        .child(
                            v_flex()
                                .gap_1p5()
                                .child(
                                    Label::new("Background opacity")
                                        .text_sm()
                                        .text_color(theme.foreground),
                                )
                                .child(
                                    Label::new("Transparency for Mica and Acrylic materials")
                                        .text_xs()
                                        .text_color(theme.muted),
                                )
                                .child(opacity_chips),
                        ),
                ),
        );
        if !self.hotkey_errors.is_empty() {
            content = content.child(
                v_flex()
                    .gap_1()
                    .p_3()
                    .flex_shrink_0()
                    .rounded(sp(RADIUS_MD))
                    .bg(theme.search_bg)
                    .border_1()
                    .border_color(theme.danger)
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(inline_icon(IconName::TriangleAlert, theme.danger))
                            .child(
                                Label::new("Hotkey registration issues")
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(theme.danger),
                            ),
                    )
                    .children(self.hotkey_errors.iter().map(|error| {
                        Label::new(error.clone())
                            .text_xs()
                            .text_color(theme.muted)
                    })),
            );
        }
        content = content.child(
            v_flex()
                .gap_2()
                .flex_shrink_0()
                .child(section_heading(CoreIcon::Eye, "Search visibility", &theme))
                .child(self.render_kind_switch(
                    "Applications",
                    "Show applications in Root Search and keep their hotkeys active",
                    EntryKind::Application,
                    apps_enabled,
                    cx,
                ))
                .child(self.render_kind_switch(
                    "Commands",
                    "Show built-in commands in Root Search",
                    EntryKind::Command,
                    commands_enabled,
                    cx,
                ))
                .child(self.render_kind_switch(
                    "System Actions",
                    "Show system actions in Root Search",
                    EntryKind::SystemAction,
                    system_enabled,
                    cx,
                )),
        );
        content = content.child(
            v_flex()
                .gap_2()
                .flex_shrink_0()
                .child(section_heading(CoreIcon::Folder, "Settings file", &theme))
                .child(
                    h_flex()
                        .items_center()
                        .gap_3()
                        .p_3()
                        .rounded(sp(RADIUS_MD))
                        .bg(theme.search_bg)
                        .border_1()
                        .border_color(theme.window_border)
                        .child(icon_tile(CoreIcon::Folder, theme.muted, theme.tile_bg))
                        .child(
                            Label::new(settings_path)
                                .text_xs()
                                .text_color(theme.muted)
                                .flex_1()
                                .min_w_0(),
                        ),
                ),
        );
        content.into_any_element()
    }

    fn render_kind_switch(
        &self,
        title: &'static str,
        description: &'static str,
        kind: EntryKind,
        checked: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = PaletteTheme::dark();
        let slug = match kind {
            EntryKind::Application => "application",
            EntryKind::Command => "command",
            EntryKind::SystemAction => "system-action",
            EntryKind::QueryResult => "query-result",
        };
        let icon = match kind {
            EntryKind::Application => CoreIcon::App,
            EntryKind::Command => CoreIcon::Command,
            EntryKind::SystemAction => CoreIcon::Monitor,
            EntryKind::QueryResult => CoreIcon::Search,
        };
        h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .rounded(sp(RADIUS_MD))
            .bg(theme.search_bg)
            .border_1()
            .border_color(theme.window_border)
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .flex_1()
                    .min_w_0()
                    .child(icon_tile(icon, theme.muted, theme.tile_bg))
                    .child(
                        v_flex()
                            .gap_0p5()
                            .child(
                                Label::new(title)
                                    .text_sm()
                                    .text_color(theme.foreground)
                                    .truncate(),
                            )
                            .child(
                                Label::new(description)
                                    .text_xs()
                                    .text_color(theme.muted),
                            ),
                    ),
            )
            .child(
                Switch::new(format!("kind-switch-{slug}"))
                    .checked(checked)
                    .on_change(cx.listener(move |this, value, _, cx| {
                        this.set_kind_enabled(kind, *value, cx);
                    })),
            )
            .into_any_element()
    }

    fn render_settings_shortcuts(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, entry) in self.settings_entries.iter().enumerate() {
            let selected = index == self.settings_selected;
            let alias = self
                .core
                .settings
                .aliases
                .get(&entry.preference_key)
                .cloned();
            let hotkey = self
                .core
                .settings
                .entry_hotkeys
                .get(&entry.preference_key)
                .map(|hotkey| hotkey.display());
            let preference_key = entry.preference_key.clone();
            let title = entry.name.clone();
            let entry_id = entry.id.clone();

            let mut row = div()
                .id(("settings-entry", index))
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .h(sp(ROW_HEIGHT))
                .px_2()
                .whitespace_nowrap()
                .flex_shrink_0()
                .rounded(sp(RADIUS_MD))
                .when(selected, |this| this.bg(theme.row_selected))
                .hover(|style| style.bg(theme.row_hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.settings_selected = index;
                    let action = ActionCommand::OpenEntry(entry_id.clone());
                    let now = now_secs();
                    let effects = this.core.execute(&action, "", now);
                    this.apply_effects(effects, window, cx);
                }))
                .child(entry_icon(entry, &theme))
                .child(
                    Label::new(entry.name.clone())
                        .text_sm()
                        .text_color(theme.foreground)
                        .flex_1()
                        .min_w_0()
                        .truncate(),
                );

            if let Some(alias) = alias {
                row = row.child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new(("alias-button", index))
                                .small()
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .ghost()
                                .icon(IconName::Tag)
                                .label(alias)
                                .on_click(cx.listener({
                                    let key = preference_key.clone();
                                    let title = title.clone();
                                    move |this, _, window, cx| {
                                        this.execute_action(
                                            ActionCommand::SetAlias {
                                                preference_key: key.clone(),
                                                title: title.clone(),
                                            },
                                            window,
                                            cx,
                                        );
                                    }
                                })),
                        )
                        .child(
                            Button::new(("clear-alias", index))
                                .small()
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .ghost()
                                .icon(IconName::X)
                                .text_color(theme.danger)
                                .on_click(cx.listener({
                                    let key = preference_key.clone();
                                    move |this, _, window, cx| {
                                        let now = now_secs();
                                        let effects = this.core.execute(
                                            &ActionCommand::ClearAlias {
                                                preference_key: key.clone(),
                                            },
                                            "",
                                            now,
                                        );
                                        this.apply_effects(effects, window, cx);
                                    }
                                })),
                        ),
                );
            } else {
                row = row.child(
                    Button::new(("set-alias", index))
                        .small()
                        .whitespace_nowrap()
                        .flex_shrink_0()
                        .ghost()
                        .icon(IconName::Tag)
                        .label("Set Alias")
                        .on_click(cx.listener({
                            let key = preference_key.clone();
                            let title = title.clone();
                            move |this, _, window, cx| {
                                this.execute_action(
                                    ActionCommand::SetAlias {
                                        preference_key: key.clone(),
                                        title: title.clone(),
                                    },
                                    window,
                                    cx,
                                );
                            }
                        })),
                );
            }

            if let Some(hotkey) = hotkey {
                row = row.child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new(("hotkey-button", index))
                                .small()
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .ghost()
                                .icon(IconName::Keyboard)
                                .label(hotkey)
                                .on_click(cx.listener({
                                    let key = preference_key.clone();
                                    let title = title.clone();
                                    move |this, _, window, cx| {
                                        this.execute_action(
                                            ActionCommand::SetHotkey {
                                                preference_key: key.clone(),
                                                title: title.clone(),
                                            },
                                            window,
                                            cx,
                                        );
                                    }
                                })),
                        )
                        .child(
                            Button::new(("clear-hotkey", index))
                                .small()
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .ghost()
                                .icon(IconName::X)
                                .text_color(theme.danger)
                                .on_click(cx.listener({
                                    let key = preference_key.clone();
                                    move |this, _, window, cx| {
                                        let now = now_secs();
                                        let effects = this.core.execute(
                                            &ActionCommand::ClearHotkey {
                                                preference_key: key.clone(),
                                            },
                                            "",
                                            now,
                                        );
                                        this.apply_effects(effects, window, cx);
                                    }
                                })),
                        ),
                );
            } else {
                row = row.child(
                    Button::new(("set-hotkey", index))
                        .small()
                        .whitespace_nowrap()
                        .flex_shrink_0()
                        .ghost()
                        .icon(IconName::Keyboard)
                        .label("Set Hotkey")
                        .on_click(cx.listener({
                            let key = preference_key.clone();
                            let title = title.clone();
                            move |this, _, window, cx| {
                                this.execute_action(
                                    ActionCommand::SetHotkey {
                                        preference_key: key.clone(),
                                        title: title.clone(),
                                    },
                                    window,
                                    cx,
                                );
                            }
                        })),
                );
            }

            rows.push(row.into_any_element());
        }
        if self.settings_entries.is_empty() {
            rows.push(
                div()
                    .p_4()
                    .flex()
                    .justify_center()
                    .text_sm()
                    .text_color(theme.muted)
                    .child("No entries match your search")
                    .into_any_element(),
            );
        }

        v_flex()
            .flex_1()
            .min_h_0()
            .gap_3()
            .px_4()
            .py_3()
            .child(search_box(&self.settings_search_input, &theme))
            .child(
                div()
                    .id("settings-list")
                    .flex()
                    .flex_col()
                    .px_1()
                    .py_1()
                    .gap_0p5()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.settings_scroll_handle)
                    .children(rows),
            )
            .into_any_element()
    }

    fn render_settings_applications(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, entry) in self.settings_entries.iter().enumerate() {
            let selected = index == self.settings_selected;
            let preference_key = entry.preference_key.clone();
            let favorite = self.core.settings.is_favorite(&preference_key);
            let enabled = !self
                .core
                .settings
                .disabled_entries
                .contains(&preference_key)
                && !self
                    .core
                    .settings
                    .disabled_kinds
                    .contains(&EntryKind::Application);
            let hotkey = self
                .core
                .settings
                .entry_hotkeys
                .get(&preference_key)
                .map(|hotkey| hotkey.display());
            let alias = self
                .core
                .settings
                .aliases
                .get(&preference_key)
                .cloned();

            let mut row = div()
                .id(("app-settings-row", index))
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .h(sp(ROW_HEIGHT))
                .px_2()
                .whitespace_nowrap()
                .flex_shrink_0()
                .rounded(sp(RADIUS_MD))
                .when(selected, |this| this.bg(theme.row_selected))
                .hover(|style| style.bg(theme.row_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_selected = index;
                    cx.notify();
                }))
                .child(entry_icon(entry, &theme))
                .child(
                    Label::new(entry.name.clone())
                        .text_sm()
                        .text_color(theme.foreground)
                        .flex_1()
                        .min_w_0()
                        .truncate(),
                )
                .child(
                    Label::new(entry.subtitle.clone().unwrap_or_default())
                        .text_xs()
                        .text_color(theme.muted)
                        .max_w(sp(160.))
                        .truncate()
                        .flex_shrink_0(),
                );
            if let Some(alias) = alias {
                row = row.child(
                    div()
                        .px_1p5()
                        .py_0p5()
                        .rounded(sp(RADIUS_SM))
                        .bg(theme.accent_soft)
                        .text_xs()
                        .text_color(theme.accent)
                        .child(alias),
                );
            }
            if let Some(hotkey) = hotkey {
                row = row.child(kbd_chip(hotkey, &theme));
            }
            row = row.child(
                Button::new(("app-favorite", index))
                    .small()
                    .whitespace_nowrap()
                    .flex_shrink_0()
                    .ghost()
                    .icon(IconName::Star)
                    .when(favorite, |button| button.primary())
                    .on_click(cx.listener({
                        let key = preference_key.clone();
                        move |this, _, window, cx| {
                            let now = now_secs();
                            let effects = this.core.execute(
                                &ActionCommand::ToggleFavorite {
                                    preference_key: key.clone(),
                                },
                                "",
                                now,
                            );
                            this.apply_effects(effects, window, cx);
                        }
                    })),
            );
            row = row.child(
                Switch::new(format!("app-enabled-{index}"))
                    .checked(enabled)
                    .on_change(cx.listener({
                        let key = preference_key.clone();
                        move |this, value, _, cx| {
                            if *value {
                                this.core.settings.disabled_entries.remove(&key);
                            } else {
                                this.core.settings.disabled_entries.insert(key.clone());
                            }
                            this.core.save();
                            this.reload_hotkeys(cx);
                            this.refresh_results();
                            this.refresh_settings_entries();
                            cx.notify();
                        }
                    })),
            );
            rows.push(row.into_any_element());
        }
        if self.settings_entries.is_empty() {
            rows.push(
                div()
                    .p_4()
                    .flex()
                    .justify_center()
                    .text_sm()
                    .text_color(theme.muted)
                    .child("No applications match your search")
                    .into_any_element(),
            );
        }

        v_flex()
            .flex_1()
            .min_h_0()
            .gap_3()
            .px_4()
            .py_3()
            .child(search_box(&self.settings_search_input, &theme))
            .child(
                div()
                    .id("app-settings-list")
                    .flex()
                    .flex_col()
                    .px_1()
                    .py_1()
                    .gap_0p5()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.settings_scroll_handle)
                    .children(rows),
            )
            .into_any_element()
    }

    fn render_settings_about(&self, _cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        v_flex()
            .flex_1()
            .p_4()
            .gap_3()
            .items_center()
            .justify_center()
            .child(
                img(Arc::new(Image::from_bytes(
                    ImageFormat::Png,
                    include_bytes!("../../assets/icon.png").to_vec(),
                )))
                .size(sp(72.))
                .flex_shrink_0(),
            )
            .child(
                Label::new("Mestlauch")
                    .text_lg()
                    .font_semibold()
                    .text_color(theme.foreground),
            )
            .child(
                Label::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                    .text_sm()
                    .text_color(theme.muted),
            )
            .child(
                Label::new("A fast, keyboard-first launcher built with GPUI Kit.")
                    .text_sm()
                    .text_color(theme.muted),
            )
            .child(
                Label::new(format!(
                    "Press {} to open Mestlauch from anywhere.",
                    self.core.settings.launcher_hotkey.display()
                ))
                .text_xs()
                .text_color(theme.muted),
            )
            .into_any_element()
    }

    fn render_clipboard_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        h_flex()
            .items_center()
            .gap_2()
            .h(sp(52.))
            .px_3()
            .flex_shrink_0()
            .border_b_1()
            .border_color(theme.window_border)
            .child(
                div()
                    .id("clipboard-back")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(sp(26.))
                    .rounded_full()
                    .flex_shrink_0()
                    .cursor_pointer()
                    .bg(theme.search_bg)
                    .hover(|style| style.bg(theme.row_hover))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_clipboard_view(window, cx);
                    }))
                    .child(inline_icon(IconName::ChevronLeft, theme.muted)),
            )
            .child(
                Input::new(&self.search_input)
                    .appearance(false)
                    .cleanable(false)
                    .flex_1(),
            )
            .child(
                h_flex()
                    .id("clipboard-filter-button")
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .w(sp(150.))
                    .px_3()
                    .py_1p5()
                    .rounded(sp(RADIUS_MD))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .bg(theme.search_bg)
                    .border_1()
                    .border_color(if self.clipboard_filter_open {
                        theme.accent
                    } else {
                        theme.search_border
                    })
                    .hover(|style| style.bg(theme.row_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_clipboard_filter_dropdown(cx);
                    }))
                    .child(
                        Label::new(clipboard_filter_title(self.clipboard_filter))
                            .text_sm()
                            .text_color(theme.foreground),
                    )
                    .child(inline_icon(IconName::ChevronDown, theme.muted)),
            )
            .into_any_element()
    }

    fn render_clipboard_filter_dropdown(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let mut items: Vec<AnyElement> = Vec::new();
        for (index, filter) in ClipboardFilter::ALL.iter().copied().enumerate() {
            let selected = index == self.clipboard_filter_selected;
            let active = filter == self.clipboard_filter;
            items.push(
                h_flex()
                    .id(("clipboard-filter-option", index))
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .rounded(sp(RADIUS_SM))
                    .cursor_pointer()
                    .whitespace_nowrap()
                    .when(selected, |this| this.bg(theme.row_selected))
                    .hover(|style| style.bg(theme.row_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_clipboard_filter(filter, cx);
                    }))
                    .child(
                        Label::new(clipboard_filter_title(filter))
                            .text_sm()
                            .text_color(theme.foreground),
                    )
                    .when(active, |this| {
                        this.child(inline_icon(IconName::Check, theme.accent))
                    })
                    .into_any_element(),
            );
        }
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .child(
                div()
                    .id("clipboard-filter-backdrop")
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clipboard_filter_open = false;
                        cx.notify();
                    })),
            )
            .child(
                v_flex()
                    .id("clipboard-filter-dropdown")
                    .absolute()
                    .top(sp(56.))
                    .right(sp(12.))
                    .w(sp(150.))
                    .p_1()
                    .gap_0p5()
                    .rounded(sp(RADIUS_MD))
                    .bg(theme.panel_bg)
                    .border_1()
                    .border_color(theme.window_border)
                    .shadow_lg()
                    .occlude()
                    .children(items),
            )
            .into_any_element()
    }

    fn render_clipboard_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let list = self.render_clipboard_list(cx);
        let preview = self.render_clipboard_preview(cx);
        let mut body = div()
            .relative()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(list)
            .child(preview);
        if self.action_panel.is_some() {
            body = body.child(self.render_action_panel(cx));
        }
        body.into_any_element()
    }

    fn render_clipboard_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        if self.clipboard_items.is_empty() {
            let empty_title = if self.query.trim().is_empty()
                && self.clipboard_filter == ClipboardFilter::All
            {
                "No clipboard history yet"
            } else {
                "No matching clipboard items"
            };
            return v_flex()
                .w(sp(300.))
                .flex_shrink_0()
                .h_full()
                .items_center()
                .justify_center()
                .gap_2()
                .p_4()
                .border_r_1()
                .border_color(theme.window_border)
                .child(inline_core_icon(CoreIcon::ClipboardList, theme.subtle))
                .child(
                    Label::new(empty_title)
                        .text_sm()
                        .text_color(theme.muted),
                )
                .child(
                    Label::new("Copy text, links, images, or files and they'll appear here.")
                        .text_xs()
                        .text_color(theme.subtle),
                )
                .into_any_element();
        }
        let mut rows: Vec<AnyElement> = Vec::new();
        for row in &self.clipboard_rows {
            match row {
                ClipboardRow::Header { title } => {
                    rows.push(
                        div()
                            .px_2()
                            .pt_3()
                            .pb_1p5()
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .text_xs()
                            .font_medium()
                            .text_color(theme.muted)
                            .child(*title)
                            .into_any_element(),
                    );
                }
                ClipboardRow::Item { index } => {
                    let index = *index;
                    let Some(item) = self.clipboard_items.get(index) else {
                        continue;
                    };
                    let selected = index == self.clipboard_selected;
                    rows.push(
                        h_flex()
                            .id(("clipboard-row", index))
                            .items_center()
                            .gap_2()
                            .h(sp(40.))
                            .px_2()
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .rounded(sp(RADIUS_MD))
                            .cursor_pointer()
                            .when(selected, |this| this.bg(theme.row_selected))
                            .hover(|style| style.bg(theme.row_hover))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.clipboard_filter_open = false;
                                if this.clipboard_selected == index {
                                    this.confirm_clipboard_selection(window, cx);
                                } else {
                                    this.clipboard_selected = index;
                                    this.load_clipboard_preview_image();
                                    let row = this.clipboard_row_for_item(index);
                                    this.clipboard_scroll_handle.scroll_to_item(row);
                                    cx.notify();
                                }
                            }))
                            .child(clipboard_row_icon(item, &theme))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .child(
                                        Label::new(item.display_title())
                                            .text_sm()
                                            .text_color(theme.foreground)
                                            .truncate(),
                                    ),
                            )
                            .into_any_element(),
                    );
                }
            }
        }
        div()
            .id("clipboard-list")
            .flex()
            .flex_col()
            .w(sp(300.))
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .px_2()
            .pt_2()
            .pb_2()
            .gap_0p5()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(theme.window_border)
            .track_scroll(&self.clipboard_scroll_handle)
            .children(rows)
            .into_any_element()
    }

    fn render_clipboard_preview(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let Some(item) = self.clipboard_items.get(self.clipboard_selected) else {
            return v_flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .h_full()
                .items_center()
                .justify_center()
                .gap_2()
                .p_4()
                .child(inline_core_icon(CoreIcon::Clipboard, theme.subtle))
                .child(
                    Label::new("Select an item to preview")
                        .text_sm()
                        .text_color(theme.muted),
                )
                .into_any_element();
        };
        let content = match item.kind {
            ClipboardKind::Image => self.render_clipboard_image_preview(item, &theme),
            ClipboardKind::Files => self.render_clipboard_files_preview(item, &theme),
            ClipboardKind::Color => self.render_clipboard_color_preview(item, &theme),
            _ => self.render_clipboard_text_preview(item, &theme),
        };
        let source_app = item
            .source_app
            .clone()
            .filter(|app| !app.trim().is_empty())
            .unwrap_or_else(|| "Unknown".to_string());
        let first_copied = if item.first_copied_at > 0.0 {
            item.first_copied_at
        } else {
            item.captured_at
        };
        let primary_label = self.core.settings.clipboard_primary_action.label();
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .p_4()
                    .overflow_hidden()
                    .child(content),
            )
            .child(div().h(sp(1.)).w_full().bg(theme.window_border))
            .child(
                v_flex()
                    .flex_shrink_0()
                    .gap_1p5()
                    .px_4()
                    .pt_3()
                    .pb_2()
                    .child(
                        Label::new("Information")
                            .text_xs()
                            .font_medium()
                            .text_color(theme.muted),
                    )
                    .child(clipboard_info_row(
                        "Application",
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(sp(16.))
                                    .rounded(sp(4.))
                                    .bg(theme.tile_bg)
                                    .child(
                                        Icon::new(IconName::AppWindow)
                                            .size(sp(10.))
                                            .text_color(theme.muted),
                                    ),
                            )
                            .child(
                                Label::new(source_app)
                                    .text_sm()
                                    .text_color(theme.foreground),
                            )
                            .into_any_element(),
                        &theme,
                    ))
                    .child(clipboard_info_row(
                        "Content type",
                        Label::new(item.kind_label())
                            .text_sm()
                            .text_color(theme.foreground)
                            .into_any_element(),
                        &theme,
                    ))
                    .child(clipboard_info_row(
                        "Times copied",
                        Label::new(item.copy_count.max(1).to_string())
                            .text_sm()
                            .text_color(theme.foreground)
                            .into_any_element(),
                        &theme,
                    ))
                    .child(clipboard_info_row(
                        "Last copied",
                        Label::new(platform::format_local_datetime(item.captured_at))
                            .text_sm()
                            .text_color(theme.foreground)
                            .into_any_element(),
                        &theme,
                    ))
                    .child(clipboard_info_row(
                        "First copied",
                        Label::new(platform::format_local_datetime(first_copied))
                            .text_sm()
                            .text_color(theme.foreground)
                            .into_any_element(),
                        &theme,
                    )),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .justify_end()
                    .px_4()
                    .pb_4()
                    .pt_1()
                    .child(
                        h_flex()
                            .id("clipboard-primary-split")
                            .items_center()
                            .rounded(sp(RADIUS_MD))
                            .border_1()
                            .border_color(theme.pill_border)
                            .bg(theme.pill_bg)
                            .overflow_hidden()
                            .child(
                                div()
                                    .id("clipboard-primary-action")
                                    .px_3()
                                    .py_1p5()
                                    .cursor_pointer()
                                    .whitespace_nowrap()
                                    .hover(|style| style.bg(theme.row_hover))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_clipboard_selection(window, cx);
                                    }))
                                    .child(
                                        Label::new(primary_label)
                                            .text_sm()
                                            .text_color(theme.foreground),
                                    ),
                            )
                            .child(div().w(sp(1.)).h(sp(20.)).bg(theme.window_border))
                            .child(
                                div()
                                    .id("clipboard-primary-actions")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .px_2()
                                    .py_1p5()
                                    .cursor_pointer()
                                    .hover(|style| style.bg(theme.row_hover))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_clipboard_action_panel(window, cx);
                                    }))
                                    .child(inline_icon(IconName::ChevronRight, theme.muted)),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_clipboard_text_preview(
        &self,
        item: &ClipboardItem,
        theme: &PaletteTheme,
    ) -> AnyElement {
        let text = item.text.clone().unwrap_or_default();
        let preview = crate::core::clipboard::truncate_chars(&text, 20_000);
        let color = if item.kind == ClipboardKind::Link {
            theme.accent
        } else {
            theme.foreground
        };
        div()
            .id("clipboard-preview-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                Label::new(preview)
                    .text_sm()
                    .text_color(color)
                    .whitespace_normal(),
            )
            .into_any_element()
    }

    fn render_clipboard_color_preview(
        &self,
        item: &ClipboardItem,
        theme: &PaletteTheme,
    ) -> AnyElement {
        let text = item.text.clone().unwrap_or_default();
        let mut content = v_flex()
            .size_full()
            .gap_3()
            .items_center()
            .justify_center();
        if let Some(rgb) = parse_color(&text) {
            content = content
                .child(
                    div()
                        .size(sp(84.))
                        .rounded_full()
                        .bg(rgba((rgb << 8) | 0xFF))
                        .border_2()
                        .border_color(rgba(0xFFFFFF26)),
                )
                .child(
                    Label::new(color_hex(rgb))
                        .text_lg()
                        .font_semibold()
                        .text_color(theme.foreground),
                );
        } else {
            content = content.child(
                Label::new(text)
                    .text_sm()
                    .text_color(theme.foreground),
            );
        }
        content.into_any_element()
    }

    fn render_clipboard_image_preview(
        &self,
        item: &ClipboardItem,
        theme: &PaletteTheme,
    ) -> AnyElement {
        let Some((id, bytes)) = &self.clipboard_preview_image else {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(
                    Label::new("Image preview unavailable")
                        .text_sm()
                        .text_color(theme.muted),
                )
                .into_any_element();
        };
        if id != &item.id {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(
                    Label::new("Loading preview…")
                        .text_sm()
                        .text_color(theme.muted),
                )
                .into_any_element();
        }
        let (width, height) = fit_dimensions(item.image_width, item.image_height, 420.0, 260.0);
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .child(
                img(Arc::new(Image::from_bytes(
                    ImageFormat::Png,
                    bytes.as_ref().clone(),
                )))
                .w(sp(width.max(1.0)))
                .h(sp(height.max(1.0)))
                .rounded(sp(RADIUS_MD))
                .object_fit(ObjectFit::Contain),
            )
            .into_any_element()
    }

    fn render_clipboard_files_preview(
        &self,
        item: &ClipboardItem,
        theme: &PaletteTheme,
    ) -> AnyElement {
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, file) in item.files.iter().enumerate() {
            let name = file_name(file);
            let parent = std::path::Path::new(file)
                .parent()
                .map(|parent| parent.display().to_string())
                .unwrap_or_default();
            rows.push(
                h_flex()
                    .id(("clipboard-file", index))
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .rounded(sp(RADIUS_SM))
                    .bg(theme.tile_bg)
                    .child(icon_tile(CoreIcon::FileText, theme.muted, theme.search_bg))
                    .child(
                        v_flex()
                            .gap_0p5()
                            .flex_1()
                            .min_w_0()
                            .child(
                                Label::new(name)
                                    .text_sm()
                                    .text_color(theme.foreground)
                                    .truncate(),
                            )
                            .child(
                                Label::new(parent)
                                    .text_xs()
                                    .text_color(theme.muted)
                                    .truncate(),
                            ),
                    )
                    .into_any_element(),
            );
        }
        div()
            .id("clipboard-files-scroll")
            .size_full()
            .flex()
            .flex_col()
            .gap_1()
            .overflow_y_scroll()
            .children(rows)
            .into_any_element()
    }

    fn render_setting_switch(
        &self,
        id: &'static str,
        title: &'static str,
        description: &'static str,
        checked: bool,
        on_change: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let theme = PaletteTheme::dark();
        h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                v_flex()
                    .gap_0p5()
                    .flex_1()
                    .min_w_0()
                    .child(
                        Label::new(title)
                            .text_sm()
                            .text_color(theme.foreground),
                    )
                    .child(
                        Label::new(description)
                            .text_xs()
                            .text_color(theme.muted),
                    ),
            )
            .child(Switch::new(id).checked(checked).on_change(on_change))
            .into_any_element()
    }

    fn render_settings_clipboard(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let settings = &self.core.settings;
        let history_path = crate::storage::clipboard_path().display().to_string();
        let mut retention_chips = h_flex().gap_1p5().flex_wrap();
        for (index, (label, days)) in [
            ("1 Day", 1u32),
            ("1 Week", 7),
            ("1 Month", 30),
            ("3 Months", 90),
            ("6 Months", 180),
            ("1 Year", 365),
            ("Unlimited", 0),
        ]
        .into_iter()
        .enumerate()
        {
            let selected = settings.clipboard_retention_days == days;
            retention_chips = retention_chips.child(option_chip(
                ("clipboard-retention-chip", index),
                label,
                selected,
                &theme,
                cx.listener(move |this, _, _, cx| {
                    this.set_clipboard_retention(days, cx);
                }),
            ));
        }
        let mut max_chips = h_flex().gap_1p5().flex_wrap();
        for (index, max_items) in [50usize, 100, 200, 500, 1000].into_iter().enumerate() {
            let selected = settings.clipboard_max_items == max_items;
            max_chips = max_chips.child(option_chip(
                ("clipboard-max-chip", index),
                format!("{max_items}"),
                selected,
                &theme,
                cx.listener(move |this, _, _, cx| {
                    this.set_clipboard_max_items(max_items, cx);
                }),
            ));
        }
        let mut primary_chips = h_flex().gap_1p5().flex_wrap();
        for (index, action) in ClipboardPrimaryAction::ALL.into_iter().enumerate() {
            let selected = settings.clipboard_primary_action == action;
            primary_chips = primary_chips.child(option_chip(
                ("clipboard-primary-chip", index),
                action.label(),
                selected,
                &theme,
                cx.listener(move |this, _, _, cx| {
                    this.set_clipboard_primary_action(action, cx);
                }),
            ));
        }
        let mut ignored_chips = h_flex().gap_1p5().flex_wrap();
        for (index, app) in settings.clipboard_ignored_apps.iter().enumerate() {
            let app_name = app.clone();
            ignored_chips = ignored_chips.child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .rounded_full()
                    .bg(theme.search_bg)
                    .border_1()
                    .border_color(theme.window_border)
                    .child(
                        Label::new(app.clone())
                            .text_xs()
                            .text_color(theme.foreground),
                    )
                    .child(
                        div()
                            .id(("ignored-app-remove", index))
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(sp(16.))
                            .rounded_full()
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.danger_soft))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_ignored_app(&app_name, cx);
                            }))
                            .child(inline_icon(IconName::X, theme.muted)),
                    ),
            );
        }
        let mut content = v_flex()
            .id("settings-clipboard")
            .flex_1()
            .min_h_0()
            .px_4()
            .py_3()
            .gap_4()
            .overflow_y_scroll();
        content = content.child(
            v_flex()
                .gap_2()
                .flex_shrink_0()
                .child(section_heading(CoreIcon::Clipboard, "Clipboard History", &theme))
                .child(
                    v_flex()
                        .gap_4()
                        .p_3()
                        .rounded(sp(RADIUS_MD))
                        .bg(theme.search_bg)
                        .border_1()
                        .border_color(theme.window_border)
                        .child(self.render_setting_switch(
                            "clipboard-enabled",
                            "Enable clipboard history",
                            "Record copied text, links, emails, colors, images, and files",
                            settings.clipboard_enabled,
                            cx.listener(|this, value, window, cx| {
                                this.set_clipboard_enabled(*value, window, cx);
                            }),
                        ))
                        .child(
                            v_flex()
                                .gap_1p5()
                                .child(
                                    Label::new("Keep history for")
                                        .text_sm()
                                        .text_color(theme.foreground),
                                )
                                .child(
                                    Label::new(
                                        "Pinned entries are kept until you unpin or delete them",
                                    )
                                    .text_xs()
                                    .text_color(theme.muted),
                                )
                                .child(retention_chips),
                        )
                        .child(
                            v_flex()
                                .gap_1p5()
                                .child(
                                    Label::new("Max items")
                                        .text_sm()
                                        .text_color(theme.foreground),
                                )
                                .child(
                                    Label::new("Oldest unpinned entries are removed first")
                                        .text_xs()
                                        .text_color(theme.muted),
                                )
                                .child(max_chips),
                        )
                        .child(self.render_setting_switch(
                            "clipboard-images",
                            "Capture images",
                            "Store copied images and screenshots with a preview",
                            settings.clipboard_capture_images,
                            cx.listener(|this, value, _, cx| {
                                this.set_clipboard_capture_images(*value, cx);
                            }),
                        ))
                        .child(self.render_setting_switch(
                            "clipboard-confidential",
                            "Ignore confidential content",
                            "Skip clipboard content marked by password managers",
                            settings.clipboard_ignore_confidential,
                            cx.listener(|this, value, _, cx| {
                                this.set_clipboard_ignore_confidential(*value, cx);
                            }),
                        ))
                        .child(self.render_setting_switch(
                            "clipboard-plain",
                            "Prefer pasting as plain text",
                            "Strip rich formatting when pasting from history",
                            settings.clipboard_prefer_plain_text,
                            cx.listener(|this, value, _, cx| {
                                this.set_clipboard_prefer_plain_text(*value, cx);
                            }),
                        ))
                        .child(
                            v_flex()
                                .gap_1p5()
                                .child(
                                    Label::new("Primary action")
                                        .text_sm()
                                        .text_color(theme.foreground),
                                )
                                .child(
                                    Label::new(
                                        "What pressing Enter does on a selected entry",
                                    )
                                    .text_xs()
                                    .text_color(theme.muted),
                                )
                                .child(primary_chips),
                        ),
                ),
        );
        content = content.child(
            v_flex()
                .gap_2()
                .flex_shrink_0()
                .child(section_heading(CoreIcon::EyeOff, "Ignored apps", &theme))
                .child(
                    v_flex()
                        .gap_2()
                        .p_3()
                        .rounded(sp(RADIUS_MD))
                        .bg(theme.search_bg)
                        .border_1()
                        .border_color(theme.window_border)
                        .child(
                            Label::new(
                                "Clipboard content copied from these apps is not recorded",
                            )
                            .text_xs()
                            .text_color(theme.muted),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            Input::new(&self.clipboard_ignore_input)
                                                .cleanable(false),
                                        ),
                                )
                                .child(
                                    Button::new("clipboard-add-ignored")
                                        .small()
                                        .whitespace_nowrap()
                                        .flex_shrink_0()
                                        .label("Add")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.add_ignored_app(window, cx);
                                        })),
                                ),
                        )
                        .when(!settings.clipboard_ignored_apps.is_empty(), |this| {
                            this.child(ignored_chips)
                        }),
                ),
        );
        content = content.child(
            v_flex()
                .gap_2()
                .flex_shrink_0()
                .child(section_heading(CoreIcon::Eraser, "History", &theme))
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .p_3()
                        .rounded(sp(RADIUS_MD))
                        .bg(theme.search_bg)
                        .border_1()
                        .border_color(theme.window_border)
                        .child(
                            v_flex()
                                .gap_0p5()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    Label::new(format!(
                                        "{} items · {} pinned",
                                        self.core.clipboard.len(),
                                        self.core.clipboard.pinned_count()
                                    ))
                                    .text_sm()
                                    .text_color(theme.foreground),
                                )
                                .child(
                                    Label::new(history_path)
                                        .text_xs()
                                        .text_color(theme.muted)
                                        .truncate(),
                                ),
                        )
                        .child(
                            Button::new("clipboard-clear-history")
                                .small()
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .icon(IconName::Trash)
                                .label("Clear History")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.clear_clipboard_from_settings(window, cx);
                                })),
                        ),
                ),
        );
        content.into_any_element()
    }

    fn render_footer(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.clipboard_open {
            return div().into_any_element();
        }
        let theme = PaletteTheme::dark();
        let (primary_label, primary_key) = if self.action_panel.is_some() {
            ("Run".to_string(), "Enter")
        } else if let Some(ranked) = self.flat_entries.get(self.selected) {
            (
                ranked.entry.kind.descriptor().open_verb.to_string(),
                "Enter",
            )
        } else {
            ("Open".to_string(), "Enter")
        };
        let primary_icon = CoreIcon::Play;
        let secondary = if self.action_panel.is_some() {
            Some(("Back", vec!["Esc"], CoreIcon::ArrowLeft))
        } else {
            Some(("Actions", vec!["Ctrl", "K"], CoreIcon::Sliders))
        };

        let mut pill = h_flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1p5()
            .whitespace_nowrap()
            .flex_shrink_0()
            .rounded_full()
            .bg(theme.pill_bg)
            .border_1()
            .border_color(theme.pill_border)
            .child(inline_core_icon(primary_icon, theme.muted))
            .child(
                Label::new(primary_label)
                    .text_xs()
                    .text_color(theme.muted),
            )
            .child(kbd_chip(primary_key, &theme));
        if let Some((label, keys, icon)) = secondary {
            pill = pill.child(div().w(sp(1.)).h(sp(14.)).bg(theme.window_border));
            pill = pill.child(inline_core_icon(icon, theme.muted));
            pill = pill.child(Label::new(label).text_xs().text_color(theme.muted));
            for key in keys {
                pill = pill.child(kbd_chip(key, &theme));
            }
        }

        div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(sp(80.))
            .flex()
            .flex_row()
            .items_end()
            .justify_between()
            .px_4()
            .pb_4()
            .bg(linear_gradient(
                180.0,
                linear_color_stop(theme.fade, 0.0),
                linear_color_stop(theme.window_bg, 1.0),
            ))
            .child(
                div()
                    .id("menu-button")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(sp(36.))
                    .rounded_full()
                    .flex_shrink_0()
                    .cursor_pointer()
                    .bg(theme.pill_bg)
                    .border_1()
                    .border_color(theme.pill_border)
                    .hover(|style| style.bg(theme.row_selected))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_settings_window(SettingsTab::General, window, cx);
                    }))
                    .child(inline_icon(IconName::Menu, theme.foreground)),
            )
            .child(pill)
            .into_any_element()
    }

    fn render_settings_footer(&self, _cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let show_open = matches!(
            self.settings_tab,
            SettingsTab::Shortcuts | SettingsTab::Applications
        );
        let mut pill = h_flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1p5()
            .whitespace_nowrap()
            .flex_shrink_0()
            .rounded_full()
            .bg(theme.pill_bg)
            .border_1()
            .border_color(theme.pill_border);
        if show_open {
            pill = pill
                .child(inline_core_icon(CoreIcon::Play, theme.muted))
                .child(Label::new("Open").text_xs().text_color(theme.muted))
                .child(kbd_chip("Enter", &theme))
                .child(div().w(sp(1.)).h(sp(14.)).bg(theme.window_border));
        }
        pill = pill
            .child(inline_core_icon(CoreIcon::X, theme.muted))
            .child(Label::new("Close").text_xs().text_color(theme.muted))
            .child(kbd_chip("Esc", &theme));
        div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(sp(80.))
            .flex()
            .flex_row()
            .items_end()
            .justify_end()
            .px_4()
            .pb_4()
            .bg(linear_gradient(
                180.0,
                linear_color_stop(theme.fade, 0.0),
                linear_color_stop(theme.window_bg, 1.0),
            ))
            .child(pill)
            .into_any_element()
    }

    fn render_toast(&self, message: String) -> AnyElement {
        let theme = PaletteTheme::dark();
        div()
            .absolute()
            .bottom(sp(84.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1p5()
                    .whitespace_nowrap()
                    .rounded_full()
                    .bg(theme.pill_bg)
                    .border_1()
                    .border_color(theme.pill_border)
                    .child(inline_icon(IconName::Check, theme.success))
                    .child(
                        Label::new(message)
                            .text_sm()
                            .text_color(theme.foreground),
                    ),
            )
            .into_any_element()
    }

    fn render_modal(&self, modal: ModalState, _cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let card = match modal {
            ModalState::HotkeyRecorder {
                target,
                title,
                conflict,
            } => {
                let current = match &target {
                    HotkeyTarget::ToggleLauncher => {
                        Some(self.core.settings.launcher_hotkey.display())
                    }
                    HotkeyTarget::OpenEntry(key) => self
                        .core
                        .settings
                        .entry_hotkeys
                        .get(key)
                        .map(|hotkey| hotkey.display()),
                    HotkeyTarget::RunCommand(id) => self
                        .core
                        .settings
                        .entry_hotkeys
                        .get(&format!("cmd:{id}"))
                        .map(|hotkey| hotkey.display()),
                };
                v_flex()
                    .gap_3()
                    .p_5()
                    .w(sp(420.))
                    .rounded(sp(RADIUS_LG))
                    .bg(theme.panel_bg)
                    .border_1()
                    .border_color(theme.window_border)
                    .shadow_lg()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_3()
                            .child(icon_tile(CoreIcon::Keyboard, theme.accent, theme.accent_soft))
                            .child(
                                Label::new(title)
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .flex_1()
                                    .min_w_0()
                                    .truncate(),
                            ),
                    )
                    .child(
                        Label::new("Press keys to assign a hotkey")
                            .text_sm()
                            .text_color(theme.muted),
                    )
                    .when_some(current, |this, current| {
                        this.child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(
                                    Label::new("Current:")
                                        .text_sm()
                                        .text_color(theme.muted),
                                )
                                .child(kbd_chip(current, &theme)),
                        )
                    })
                    .when_some(conflict, |this, conflict| {
                        this.child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(inline_icon(IconName::TriangleAlert, theme.danger))
                                .child(
                                    Label::new(conflict)
                                        .text_sm()
                                        .text_color(theme.danger),
                                ),
                        )
                    })
                    .child(
                        Label::new("Enter saves automatically · Backspace clears · Esc cancels")
                            .text_xs()
                            .text_color(theme.muted),
                    )
            }
            ModalState::AliasInput {
                preference_key,
                title,
            } => {
                let current = self.core.settings.aliases.get(&preference_key).cloned();
                v_flex()
                    .gap_3()
                    .p_5()
                    .w(sp(420.))
                    .rounded(sp(RADIUS_LG))
                    .bg(theme.panel_bg)
                    .border_1()
                    .border_color(theme.window_border)
                    .shadow_lg()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_3()
                            .child(icon_tile(CoreIcon::Tag, theme.accent, theme.accent_soft))
                            .child(
                                Label::new(format!("Set Alias — {title}"))
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .flex_1()
                                    .min_w_0()
                                    .truncate(),
                            ),
                    )
                    .child(
                        Label::new("Type a short keyword and press Enter")
                            .text_sm()
                            .text_color(theme.muted),
                    )
                    .when_some(current, |this, current| {
                        this.child(
                            Label::new(format!("Current alias: {current}"))
                                .text_xs()
                                .text_color(theme.muted),
                        )
                    })
                    .child(Input::new(&self.alias_input).cleanable(true))
                    .child(
                        Label::new("Esc cancels")
                            .text_xs()
                            .text_color(theme.muted),
                    )
            }
            ModalState::ClipboardRename { id, title } => {
                let current = self
                    .core
                    .clipboard
                    .get(&id)
                    .and_then(|item| item.custom_name.clone());
                v_flex()
                    .gap_3()
                    .p_5()
                    .w(sp(420.))
                    .rounded(sp(RADIUS_LG))
                    .bg(theme.panel_bg)
                    .border_1()
                    .border_color(theme.window_border)
                    .shadow_lg()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_3()
                            .child(icon_tile(CoreIcon::Pencil, theme.accent, theme.accent_soft))
                            .child(
                                Label::new(format!("Rename Entry — {title}"))
                                    .text_base()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .flex_1()
                                    .min_w_0()
                                    .truncate(),
                            ),
                    )
                    .child(
                        Label::new("Type a name and press Enter")
                            .text_sm()
                            .text_color(theme.muted),
                    )
                    .when_some(current, |this, current| {
                        this.child(
                            Label::new(format!("Current name: {current}"))
                                .text_xs()
                                .text_color(theme.muted),
                        )
                    })
                    .child(Input::new(&self.clipboard_rename_input).cleanable(true))
                    .child(
                        Label::new("Esc cancels")
                            .text_xs()
                            .text_color(theme.muted),
                    )
            }
        };
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.overlay)
            .child(card)
            .into_any_element()
    }
}

fn inline_icon(name: IconName, color: Hsla) -> AnyElement {
    Icon::new(name)
        .size(sp(INLINE_ICON_SIZE))
        .text_color(color)
        .flex_shrink_0()
        .into_any_element()
}

fn inline_core_icon(icon: CoreIcon, color: Hsla) -> AnyElement {
    inline_icon(icon_name(icon), color)
}

fn clipboard_filter_title(filter: ClipboardFilter) -> &'static str {
    match filter {
        ClipboardFilter::All => "All Types",
        ClipboardFilter::Text => "Text",
        ClipboardFilter::Links => "Links",
        ClipboardFilter::Emails => "Emails",
        ClipboardFilter::Images => "Images",
        ClipboardFilter::Files => "Files",
        ClipboardFilter::Colors => "Colors",
    }
}

fn clipboard_row_icon(item: &ClipboardItem, theme: &PaletteTheme) -> AnyElement {
    match item.kind {
        ClipboardKind::Color => {
            let color: Hsla = item
                .text
                .as_deref()
                .and_then(parse_color)
                .map(|rgb| rgba((rgb << 8) | 0xFF).into())
                .unwrap_or(theme.muted);
            div()
                .size(sp(16.))
                .rounded_full()
                .flex_shrink_0()
                .bg(color)
                .border_1()
                .border_color(rgba(0xFFFFFF26))
                .into_any_element()
        }
        ClipboardKind::Text => inline_core_icon(CoreIcon::FileText, theme.muted),
        ClipboardKind::Link => inline_core_icon(CoreIcon::Link, theme.muted),
        ClipboardKind::Email => inline_core_icon(CoreIcon::Mail, theme.muted),
        ClipboardKind::Image => inline_core_icon(CoreIcon::Image, theme.muted),
        ClipboardKind::Files => inline_core_icon(CoreIcon::Files, theme.muted),
    }
}

fn clipboard_info_row(label: &'static str, value: AnyElement, theme: &PaletteTheme) -> AnyElement {
    h_flex()
        .items_center()
        .justify_between()
        .gap_3()
        .min_h(sp(24.))
        .child(
            Label::new(label)
                .text_sm()
                .text_color(theme.muted),
        )
        .child(value)
        .into_any_element()
}

fn option_chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    theme: &PaletteTheme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px_3()
        .py_1p5()
        .rounded_full()
        .cursor_pointer()
        .text_xs()
        .when(selected, |this| {
            this.bg(theme.accent_soft)
                .text_color(theme.accent)
                .border_1()
                .border_color(theme.accent)
        })
        .when(!selected, |this| {
            this.bg(theme.search_bg)
                .text_color(theme.muted)
                .border_1()
                .border_color(theme.window_border)
                .hover(|style| style.bg(theme.row_hover).text_color(theme.foreground))
        })
        .on_click(on_click)
        .child(label.into())
        .into_any_element()
}

fn icon_tile(icon: CoreIcon, color: Hsla, bg: Hsla) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(sp(ICON_SIZE))
        .rounded(sp(RADIUS_SM))
        .flex_shrink_0()
        .bg(bg)
        .child(
            Icon::new(icon_name(icon))
                .size(sp(ICON_SIZE * 0.6))
                .text_color(color),
        )
        .into_any_element()
}

fn section_heading(icon: CoreIcon, title: &'static str, theme: &PaletteTheme) -> AnyElement {
    h_flex()
        .items_center()
        .gap_2()
        .child(inline_core_icon(icon, theme.muted))
        .child(
            Label::new(title)
                .text_sm()
                .font_semibold()
                .text_color(theme.foreground),
        )
        .into_any_element()
}

fn action_section_icon(title: &str) -> CoreIcon {
    match title {
        "Actions" => CoreIcon::Play,
        "Configure" => CoreIcon::Sliders,
        "Manage" => CoreIcon::Settings,
        _ => CoreIcon::Info,
    }
}

fn section_icon(title: &str) -> IconName {
    match title {
        "Favorites" => IconName::Star,
        "Suggestions" => IconName::Sparkles,
        "Applications" => IconName::AppWindow,
        "Commands" => IconName::Command,
        "System Actions" => IconName::Monitor,
        "Results" => IconName::Search,
        _ => IconName::List,
    }
}

fn suggestion_priority(kind: EntryKind) -> u8 {
    match kind {
        EntryKind::Application => 0,
        EntryKind::Command => 1,
        EntryKind::SystemAction => 2,
        EntryKind::QueryResult => 3,
    }
}

fn kbd_chip(label: impl Into<SharedString>, theme: &PaletteTheme) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .px_2()
        .py_0p5()
        .rounded(sp(RADIUS_SM))
        .whitespace_nowrap()
        .flex_shrink_0()
        .bg(theme.kbd_bg)
        .border_1()
        .border_color(theme.window_border)
        .text_xs()
        .text_color(theme.kbd_fg)
        .child(label.into())
        .into_any_element()
}

fn entry_icon(entry: &Entry, theme: &PaletteTheme) -> AnyElement {
    if let Some(png) = &entry.icon_png {
        img(Arc::new(Image::from_bytes(
            ImageFormat::Png,
            png.as_ref().clone(),
        )))
        .size(sp(ICON_SIZE))
        .rounded(sp(RADIUS_SM))
        .flex_shrink_0()
        .into_any_element()
    } else {
        icon_tile(entry.icon, icon_tint(entry), theme.tile_bg)
    }
}

fn search_box(input: &Entity<InputState>, theme: &PaletteTheme) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_3()
        .py_1()
        .rounded(sp(RADIUS_MD))
        .bg(theme.search_bg)
        .border_1()
        .border_color(theme.search_border)
        .child(inline_icon(IconName::Search, theme.muted))
        .child(
            Input::new(input)
                .appearance(false)
                .cleanable(false)
                .flex_1(),
        )
        .into_any_element()
}

impl Render for PaletteView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = PaletteTheme::dark();
        let header = self.render_header(cx);
        let body = self.render_body(cx);
        let footer = self.render_footer(cx);
        let modal = self.modal.clone();
        let toast = self.toast.clone();
        let font_family = self.core.settings.font_family.clone();
        let font_weight = FontWeight(self.core.settings.font_weight as f32);

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .bg(theme.window_bg)
            .text_color(theme.foreground)
            .font_family(font_family)
            .font_weight(font_weight)
            .track_focus(&self.focus_handle)
            .capture_key_down(cx.listener(Self::on_key_down))
            .child(header)
            .child(body)
            .child(footer)
            .when(self.clipboard_open && self.clipboard_filter_open, |this| {
                this.child(self.render_clipboard_filter_dropdown(cx))
            })
            .when_some(toast, |this, (message, _)| {
                this.child(self.render_toast(message))
            })
            .when_some(modal, |this, modal| {
                this.child(self.render_modal(modal, cx))
            })
    }
}

pub fn open_palette(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    let settings = crate::storage::load_settings();
    set_ui_scale(settings.ui_scale);
    let opacity = if settings.background_material == BackgroundMaterial::None {
        1.0
    } else {
        settings.background_opacity
    };
    set_global_background_opacity(opacity);
    let width = sp(860.0);
    let height = sp(600.0);
    let (x, y) = cx
        .primary_display()
        .map(|display| {
            let bounds = display.visible_bounds();
            let x = bounds.origin.x + (bounds.size.width - width) / 2.0;
            let y = bounds.origin.y + sp(120.0);
            (x, y)
        })
        .unwrap_or((sp(100.0), sp(100.0)));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(x, y),
            size: size(width, height),
        })),
        titlebar: Some(TitlebarOptions {
            title: Some("Mestlauch".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        window_background: if settings.background_material == BackgroundMaterial::None {
            WindowBackgroundAppearance::Opaque
        } else {
            WindowBackgroundAppearance::MicaBackdrop
        },
        is_resizable: false,
        is_minimizable: false,
        focus: true,
        show: true,
        window_min_size: Some(size(width, height)),
        ..Default::default()
    };
    open_window(options, cx, |window, cx| {
        let view = cx.new(|cx| PaletteView::new(window, cx));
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
