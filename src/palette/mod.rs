use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::label::Label;
use gpui_kit::component::switch::Switch;
use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _, Theme, ThemeMode,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{now_secs, AppCore, Effect};
use crate::core::fuzzy::match_query;
use crate::core::hotkey::{is_modifier_key, Hotkey, HotkeyModifiers, HotkeyTarget};
use crate::core::ranking::{RankedEntry, Section};
use crate::core::{
    ActionCommand, ActionSpec, CommandView, Entry, EntryKind, EntryPayload, SettingsTab,
};
use crate::platform::{self, GlobalHotkey};
use crate::ui::icon_name;

#[derive(Clone)]
enum PaletteRow {
    Header { title: &'static str, count: usize },
    Entry { entry_index: usize },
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
}

pub struct PaletteView {
    core: AppCore,
    focus_handle: FocusHandle,
    search_input: Entity<InputState>,
    action_search_input: Entity<InputState>,
    alias_input: Entity<InputState>,
    settings_search_input: Entity<InputState>,
    query: String,
    view_stack: Vec<CommandView>,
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
    toast: Option<(String, Instant)>,
    hwnd: Option<isize>,
    visible: bool,
    hotkeys: Vec<GlobalHotkey>,
    hotkey_targets: HashMap<u32, HotkeyTarget>,
    hotkey_errors: Vec<String>,
    hotkey_tx: async_channel::Sender<u32>,
    _subscriptions: Vec<Subscription>,
}

impl PaletteView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let core = AppCore::new();
        let search_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search apps, commands, and more…")
                .clean_on_escape()
        });
        let action_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search for actions…")
        });
        let alias_input = cx.new(|cx| InputState::new(window, cx).placeholder("Type an alias…"));
        let settings_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search commands and applications…")
        });
        let focus_handle = cx.focus_handle();
        let (hotkey_tx, hotkey_rx) = async_channel::unbounded::<u32>();
        let hwnd = platform::window_hwnd(window);

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe_in(
            &search_input,
            window,
            |this: &mut Self, state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.query = state.read(cx).value().to_string();
                    this.selected = 0;
                    this.refresh_results();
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
        subscriptions.push(cx.subscribe_in(
            &settings_search_input,
            window,
            |this: &mut Self, state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.settings_query = state.read(cx).value().to_string();
                    this.settings_selected = 0;
                    this.refresh_settings_entries();
                    cx.notify();
                }
            },
        ));

        let mut view = Self {
            core,
            focus_handle,
            search_input,
            action_search_input,
            alias_input,
            settings_search_input,
            query: String::new(),
            view_stack: Vec::new(),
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
            toast: None,
            hwnd,
            visible: true,
            hotkeys: Vec::new(),
            hotkey_targets: HashMap::new(),
            hotkey_errors: Vec::new(),
            hotkey_tx,
            _subscriptions: subscriptions,
        };
        view.refresh_results();
        view.refresh_settings_entries();
        view.reload_hotkeys(cx);
        view.focus_search(window, cx);

        cx.spawn_in(window, async move |this, cx| {
            while let Ok(event_id) = hotkey_rx.recv().await {
                let _ = this.update_in(cx, |view, window, cx| {
                    view.on_hotkey_event(event_id, window, cx);
                });
            }
        })
        .detach();

        view
    }

    fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_input
            .update(cx, |state, cx| state.focus(window, cx));
    }

    fn refresh_results(&mut self) {
        let now = now_secs();
        self.sections = self.core.search(&self.query, now);
        self.flat_entries.clear();
        self.rows.clear();
        for section in &self.sections {
            self.rows.push(PaletteRow::Header {
                title: section.title,
                count: section.entries.len(),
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

        let bindings = self.core.settings.bindings();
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
            let HotkeyTarget::OpenEntry(preference_key) = &binding.target else {
                continue;
            };
            let Some(entry) = self.core.entry_by_preference_key(preference_key) else {
                continue;
            };
            if self.core.settings.is_entry_disabled(&entry) {
                continue;
            }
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
                        entry.name,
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

    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(hwnd) = self.hwnd {
            platform::show_window(hwnd);
        }
        window.activate_window();
        self.visible = true;
        self.view_stack.clear();
        self.action_panel = None;
        self.modal = None;
        self.query.clear();
        self.search_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.selected = 0;
        self.refresh_results();
        self.focus_search(window, cx);
        cx.notify();
    }

    fn hide(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(hwnd) = self.hwnd {
            platform::hide_window(hwnd);
        }
        self.visible = false;
        self.action_panel = None;
        self.modal = None;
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
                Effect::OpenView(view) => {
                    if !self.visible {
                        self.show(window, cx);
                    }
                    self.open_view(view, window, cx);
                }
                Effect::ClosePalette => {
                    self.hide(window, cx);
                    return;
                }
                Effect::Quit => {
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

    fn open_view(&mut self, view: CommandView, window: &mut Window, cx: &mut Context<Self>) {
        self.view_stack.push(view.clone());
        let CommandView::Settings(tab) = view;
        {
            self.settings_tab = tab;
            self.settings_query.clear();
            self.settings_search_input
                .update(cx, |state, cx| state.set_value("", window, cx));
            self.refresh_settings_entries();
            if matches!(tab, SettingsTab::Shortcuts | SettingsTab::Applications) {
                self.settings_search_input
                    .update(cx, |state, cx| state.focus(window, cx));
            } else {
                window.focus(&self.focus_handle, cx);
            }
        }
        self.action_panel = None;
        cx.notify();
    }

    fn pop_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.view_stack.pop();
        if let Some(CommandView::Settings(tab)) = self.view_stack.last().cloned() {
            self.settings_tab = tab;
            self.refresh_settings_entries();
            if matches!(tab, SettingsTab::Shortcuts | SettingsTab::Applications) {
                self.settings_search_input
                    .update(cx, |state, cx| state.focus(window, cx));
            } else {
                window.focus(&self.focus_handle, cx);
            }
        } else {
            self.focus_search(window, cx);
        }
        cx.notify();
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
        if matches!(tab, SettingsTab::Shortcuts | SettingsTab::Applications) {
            self.settings_search_input
                .update(cx, |state, cx| state.focus(window, cx));
        } else {
            window.focus(&self.focus_handle, cx);
        }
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
        let Some(panel) = self.action_panel.as_mut() else {
            return;
        };
        let count = panel.flat_actions().len();
        if count == 0 {
            return;
        }
        let next = (panel.selected as isize + delta).clamp(0, count as isize - 1) as usize;
        if next != panel.selected {
            panel.selected = next;
            self.action_scroll_handle.scroll_to_item(next);
            cx.notify();
        }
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
            other => {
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

    fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;

        if let Some(modal) = self.modal.clone() {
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
                                self.core.save();
                            }
                            HotkeyTarget::RunCommand(id) => {
                                self.core
                                    .settings
                                    .entry_hotkeys
                                    .remove(&format!("cmd:{id}"));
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
                            if let Some(conflict_title) =
                                self.core.conflict_for(&hotkey, &target)
                            {
                                self.modal = Some(ModalState::HotkeyRecorder {
                                    target,
                                    title,
                                    conflict: Some(format!(
                                        "Conflicts with {conflict_title}"
                                    )),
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
                        if self.view_stack.is_empty() {
                            self.focus_search(window, cx);
                        } else {
                            window.focus(&self.focus_handle, cx);
                        }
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
                        if self.view_stack.is_empty() {
                            self.focus_search(window, cx);
                        } else {
                            window.focus(&self.focus_handle, cx);
                        }
                        self.show_toast("Alias saved".to_string(), window, cx);
                        cx.stop_propagation();
                        window.prevent_default();
                        cx.notify();
                        return;
                    }
                    return;
                }
            }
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

        if !self.view_stack.is_empty() {
            if key == "escape" {
                self.pop_view(window, cx);
                cx.stop_propagation();
                window.prevent_default();
                cx.notify();
                return;
            }
            if matches!(
                self.settings_tab,
                SettingsTab::Shortcuts | SettingsTab::Applications
            ) {
                match key {
                    "up" => {
                        self.move_settings_selection(-1, cx);
                        cx.stop_propagation();
                        window.prevent_default();
                    }
                    "down" => {
                        self.move_settings_selection(1, cx);
                        cx.stop_propagation();
                        window.prevent_default();
                    }
                    "enter" if !modifiers.modified() => {
                        self.confirm_settings_selection(window, cx);
                        cx.stop_propagation();
                        window.prevent_default();
                    }
                    _ => {}
                }
            }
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
                self.open_view(CommandView::Settings(SettingsTab::General), window, cx);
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
        if !self.view_stack.is_empty() {
            return self.render_settings_header(cx);
        }
        let theme = cx.theme();
        h_flex()
            .items_center()
            .gap_2()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(theme.border)
            .child(
                Icon::new(IconName::Search)
                    .small()
                    .text_color(theme.muted_foreground),
            )
            .child(
                Input::new(&self.search_input)
                    .appearance(false)
                    .cleanable(true)
                    .flex_1(),
            )
            .into_any_element()
    }

    fn render_settings_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let mut tabs = h_flex().gap_1();
        for (index, tab) in SettingsTab::ALL.iter().copied().enumerate() {
            let active = tab == self.settings_tab;
            tabs = tabs.child(
                Button::new(("settings-tab", index))
                    .ghost()
                    .small()
                    .label(tab.title())
                    .when(active, |button| button.primary())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.set_settings_tab(tab, window, cx);
                    })),
            );
        }
        v_flex()
            .gap_2()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("settings-back")
                            .ghost()
                            .small()
                            .icon(IconName::ArrowLeft)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.pop_view(window, cx);
                            })),
                    )
                    .child(Label::new("Settings").text_lg().font_semibold()),
            )
            .child(tabs)
            .into_any_element()
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.view_stack.is_empty() {
            return self.render_settings_body(cx);
        }
        let results = self.render_results(cx);
        let mut body = h_flex().flex_1().min_h_0().w_full().child(results);
        if self.action_panel.is_some() {
            body = body.child(self.render_action_panel(cx));
        }
        body.into_any_element()
    }

    fn render_results(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted_foreground = cx.theme().muted_foreground;
        if self.rows.is_empty() {
            return v_flex()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .gap_2()
                .p_6()
                .child(
                    Icon::new(IconName::Search)
                        .size_8()
                        .text_color(muted_foreground),
                )
                .child(
                    Label::new("No results")
                        .text_sm()
                        .text_color(muted_foreground),
                )
                .into_any_element();
        }
        let mut list = v_flex().p_2().gap_0p5();
        for row in &self.rows {
            match row {
                PaletteRow::Header { title, count } => {
                    list = list.child(
                        div()
                            .px_3()
                            .pt_3()
                            .pb_1()
                            .text_xs()
                            .font_semibold()
                            .text_color(muted_foreground)
                            .child(format!("{} · {}", title.to_uppercase(), count)),
                    );
                }
                PaletteRow::Entry { entry_index } => {
                    list = list.child(self.render_entry_row(*entry_index, cx));
                }
            }
        }
        div()
            .id("results-list")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll_handle)
            .child(list)
            .into_any_element()
    }

    fn render_entry_row(&self, entry_index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(ranked) = self.flat_entries.get(entry_index) else {
            return div().into_any_element();
        };
        let entry = &ranked.entry;
        let selected = entry_index == self.selected;
        let theme = cx.theme();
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
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .rounded_md()
            .cursor_pointer()
            .when(selected, |this| this.bg(theme.list_active))
            .hover(|style| style.bg(theme.list_hover))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.selected = entry_index;
                this.confirm_selected(window, cx);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size_8()
                    .rounded_md()
                    .bg(theme.secondary)
                    .child(
                        Icon::new(icon_name(entry.icon))
                            .small()
                            .text_color(theme.foreground),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(Label::new(entry.name.clone()).text_sm().font_medium())
                    .when_some(entry.subtitle.clone(), |this, subtitle| {
                        this.child(
                            Label::new(subtitle)
                                .text_xs()
                                .text_color(theme.muted_foreground),
                        )
                    }),
            );

        if favorite {
            row = row.child(
                Icon::new(IconName::Star)
                    .xsmall()
                    .text_color(theme.warning),
            );
        }
        if let Some(alias) = alias {
            row = row.child(
                div()
                    .px_1p5()
                    .py_0p5()
                    .rounded_sm()
                    .bg(theme.accent)
                    .text_xs()
                    .text_color(theme.accent_foreground)
                    .child(alias),
            );
        }
        if let Some(hotkey) = hotkey {
            row = row.child(Kbd::label(hotkey));
        }
        row.into_any_element()
    }

    fn render_action_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(panel) = self.action_panel.as_ref() else {
            return div().into_any_element();
        };
        let theme = cx.theme();
        let sections = panel.filtered_sections();
        let mut action_index = 0usize;
        let mut list = v_flex().p_2().gap_1();
        for section in sections {
            list = list.child(
                div()
                    .px_2()
                    .pt_2()
                    .pb_1()
                    .text_xs()
                    .font_semibold()
                    .text_color(theme.muted_foreground)
                    .child(section.title),
            );
            for action in section.actions {
                let index = action_index;
                action_index += 1;
                let selected = index == panel.selected;
                let has_children = !action.children.is_empty();
                let action_for_click = action.clone();
                list = list.child(
                    div()
                        .id(("action-row", index))
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_2()
                        .py_1p5()
                        .rounded_md()
                        .cursor_pointer()
                        .when(selected, |this| this.bg(theme.list_active))
                        .hover(|style| style.bg(theme.list_hover))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Some(panel) = this.action_panel.as_mut() {
                                panel.selected = index;
                            }
                            if has_children {
                                this.confirm_action_panel(window, cx);
                            } else {
                                this.execute_action(action_for_click.command.clone(), window, cx);
                            }
                        }))
                        .child(Label::new(action.title.clone()).text_sm().flex_1())
                        .when_some(action.shortcut.clone(), |this, shortcut| {
                            this.child(Kbd::label(shortcut))
                        })
                        .when(has_children, |this| {
                            this.child(
                                Icon::new(IconName::ChevronRight)
                                    .xsmall()
                                    .text_color(theme.muted_foreground),
                            )
                        }),
                );
            }
        }
        if action_index == 0 {
            list = list.child(
                div()
                    .p_4()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("No matching actions"),
            );
        }

        div()
            .w(px(300.))
            .h_full()
            .flex()
            .flex_col()
            .border_l_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .child(
                v_flex()
                    .p_3()
                    .gap_1()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        Label::new(panel.current_level().title.clone())
                            .text_sm()
                            .font_semibold(),
                    )
                    .child(
                        Input::new(&self.action_search_input)
                            .small()
                            .cleanable(true),
                    ),
            )
            .child(
                div()
                    .id("action-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.action_scroll_handle)
                    .child(list),
            )
            .child(
                h_flex()
                    .px_3()
                    .py_2()
                    .gap_3()
                    .border_t_1()
                    .border_color(theme.border)
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("Enter to run")
                    .child("Esc to close"),
            )
            .into_any_element()
    }

    fn render_settings_body(&self, cx: &mut Context<Self>) -> AnyElement {
        match self.settings_tab {
            SettingsTab::General => self.render_settings_general(cx),
            SettingsTab::Shortcuts => self.render_settings_shortcuts(cx),
            SettingsTab::Applications => self.render_settings_applications(cx),
            SettingsTab::About => self.render_settings_about(cx),
        }
    }

    fn render_settings_general(&self, cx: &mut Context<Self>) -> AnyElement {
        let border = cx.theme().border;
        let muted_foreground = cx.theme().muted_foreground;
        let danger = cx.theme().danger;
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

        let mut content = v_flex().id("settings-general").p_4().gap_4().overflow_y_scroll();
        content = content.child(
            v_flex()
                .gap_2()
                .child(Label::new("Launcher").text_sm().font_semibold())
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .p_3()
                        .rounded_md()
                        .border_1()
                        .border_color(border)
                        .child(
                            v_flex()
                                .gap_0p5()
                                .child(Label::new("Open Mestlauch").text_sm())
                                .child(
                                    Label::new(
                                        "Global shortcut that shows or hides the launcher",
                                    )
                                    .text_xs()
                                    .text_color(muted_foreground),
                                ),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(Kbd::label(launcher_hotkey))
                                .child(
                                    Button::new("record-launcher-hotkey")
                                        .small()
                                        .label("Record")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.open_launcher_hotkey_recorder(cx);
                                        })),
                                ),
                        ),
                ),
        );
        if !self.hotkey_errors.is_empty() {
            content = content.child(
                v_flex()
                    .gap_1()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(danger)
                    .child(
                        Label::new("Hotkey registration issues")
                            .text_sm()
                            .font_semibold()
                            .text_color(danger),
                    )
                    .children(self.hotkey_errors.iter().map(|error| {
                        Label::new(error.clone())
                            .text_xs()
                            .text_color(muted_foreground)
                    })),
            );
        }
        content = content.child(
            v_flex()
                .gap_2()
                .child(Label::new("Search visibility").text_sm().font_semibold())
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
                .gap_1()
                .child(Label::new("Settings file").text_sm().font_semibold())
                .child(
                    Label::new(settings_path)
                        .text_xs()
                        .text_color(muted_foreground),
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
        let theme = cx.theme();
        let slug = match kind {
            EntryKind::Application => "application",
            EntryKind::Command => "command",
            EntryKind::SystemAction => "system-action",
            EntryKind::QueryResult => "query-result",
        };
        h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .child(
                v_flex()
                    .gap_0p5()
                    .child(Label::new(title).text_sm())
                    .child(
                        Label::new(description)
                            .text_xs()
                            .text_color(theme.muted_foreground),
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
        let theme = cx.theme();
        let mut list = v_flex().p_2().gap_0p5();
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
                .items_center()
                .gap_3()
                .px_3()
                .py_2()
                .rounded_md()
                .when(selected, |this| this.bg(theme.list_active))
                .hover(|style| style.bg(theme.list_hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.settings_selected = index;
                    let action = ActionCommand::OpenEntry(entry_id.clone());
                    let now = now_secs();
                    let effects = this.core.execute(&action, "", now);
                    this.apply_effects(effects, window, cx);
                }))
                .child(
                    Icon::new(icon_name(entry.icon))
                        .small()
                        .text_color(theme.foreground),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(Label::new(entry.name.clone()).text_sm().font_medium())
                        .child(
                            Label::new(entry.kind.descriptor().label)
                                .text_xs()
                                .text_color(theme.muted_foreground),
                        ),
                );

            if let Some(alias) = alias {
                row = row.child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new(("alias-button", index))
                                .small()
                                .ghost()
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
                                .xsmall()
                                .ghost()
                                .icon(IconName::X)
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
                        .ghost()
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
                                .ghost()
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
                                .xsmall()
                                .ghost()
                                .icon(IconName::X)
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
                        .ghost()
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

            list = list.child(row);
        }
        if self.settings_entries.is_empty() {
            list = list.child(
                div()
                    .p_6()
                    .flex()
                    .justify_center()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("No entries match your search"),
            );
        }

        v_flex()
            .flex_1()
            .min_h_0()
            .gap_2()
            .p_4()
            .child(
                Input::new(&self.settings_search_input)
                    .small()
                    .cleanable(true),
            )
            .child(
                div()
                    .id("settings-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.settings_scroll_handle)
                    .child(list),
            )
            .into_any_element()
    }

    fn render_settings_applications(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let mut list = v_flex().p_2().gap_0p5();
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
                .items_center()
                .gap_3()
                .px_3()
                .py_2()
                .rounded_md()
                .when(selected, |this| this.bg(theme.list_active))
                .hover(|style| style.bg(theme.list_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_selected = index;
                    cx.notify();
                }))
                .child(
                    Icon::new(icon_name(entry.icon))
                        .small()
                        .text_color(theme.foreground),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(Label::new(entry.name.clone()).text_sm().font_medium())
                        .child(
                            Label::new(entry.subtitle.clone().unwrap_or_default())
                                .text_xs()
                                .text_color(theme.muted_foreground),
                        ),
                );
            if let Some(alias) = alias {
                row = row.child(
                    div()
                        .px_1p5()
                        .py_0p5()
                        .rounded_sm()
                        .bg(theme.accent)
                        .text_xs()
                        .text_color(theme.accent_foreground)
                        .child(alias),
                );
            }
            if let Some(hotkey) = hotkey {
                row = row.child(Kbd::label(hotkey));
            }
            row = row.child(
                Button::new(("app-favorite", index))
                    .xsmall()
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
            list = list.child(row);
        }
        if self.settings_entries.is_empty() {
            list = list.child(
                div()
                    .p_6()
                    .flex()
                    .justify_center()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("No applications match your search"),
            );
        }

        v_flex()
            .flex_1()
            .min_h_0()
            .gap_2()
            .p_4()
            .child(
                Input::new(&self.settings_search_input)
                    .small()
                    .cleanable(true),
            )
            .child(
                div()
                    .id("app-settings-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.settings_scroll_handle)
                    .child(list),
            )
            .into_any_element()
    }

    fn render_settings_about(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        v_flex()
            .flex_1()
            .p_6()
            .gap_3()
            .items_center()
            .justify_center()
            .child(
                Icon::new(IconName::Rocket)
                    .size_12()
                    .text_color(theme.primary),
            )
            .child(Label::new("Mestlauch").text_2xl().font_semibold())
            .child(
                Label::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                    .text_sm()
                    .text_color(theme.muted_foreground),
            )
            .child(
                Label::new("A fast, keyboard-first launcher built with GPUI Kit.")
                    .text_sm()
                    .text_color(theme.muted_foreground),
            )
            .child(
                Label::new(format!(
                    "Press {} to open Mestlauch from anywhere.",
                    self.core.settings.launcher_hotkey.display()
                ))
                .text_xs()
                .text_color(theme.muted_foreground),
            )
            .into_any_element()
    }

    fn render_footer(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        h_flex()
            .px_4()
            .py_2()
            .gap_4()
            .border_t_1()
            .border_color(theme.border)
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .child(Kbd::label("Enter"))
                    .child("Run"),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .child(Kbd::label("Ctrl+K"))
                    .child("Actions"),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .child(Kbd::label("Ctrl+F"))
                    .child("Favorite"),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .child(Kbd::label("Ctrl+,"))
                    .child("Settings"),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .child(Kbd::label("Esc"))
                    .child("Close"),
            )
            .into_any_element()
    }

    fn render_modal(&self, modal: ModalState, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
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
                    .w(px(420.))
                    .rounded_lg()
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .child(Label::new(title).text_base().font_semibold())
                    .child(
                        Label::new("Press keys to assign a hotkey")
                            .text_sm()
                            .text_color(theme.muted_foreground),
                    )
                    .when_some(current, |this, current| {
                        this.child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(
                                    Label::new("Current:")
                                        .text_sm()
                                        .text_color(theme.muted_foreground),
                                )
                                .child(Kbd::label(current)),
                        )
                    })
                    .when_some(conflict, |this, conflict| {
                        this.child(Label::new(conflict).text_sm().text_color(theme.danger))
                    })
                    .child(
                        Label::new("Enter saves automatically · Backspace clears · Esc cancels")
                            .text_xs()
                            .text_color(theme.muted_foreground),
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
                    .w(px(420.))
                    .rounded_lg()
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .child(
                        Label::new(format!("Set Alias — {title}"))
                            .text_base()
                            .font_semibold(),
                    )
                    .child(
                        Label::new("Type a short keyword and press Enter")
                            .text_sm()
                            .text_color(theme.muted_foreground),
                    )
                    .when_some(current, |this, current| {
                        this.child(
                            Label::new(format!("Current alias: {current}"))
                                .text_xs()
                                .text_color(theme.muted_foreground),
                        )
                    })
                    .child(Input::new(&self.alias_input).cleanable(true))
                    .child(
                        Label::new("Esc cancels")
                            .text_xs()
                            .text_color(theme.muted_foreground),
                    )
            }
        };
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.background.opacity(0.75))
            .child(card)
            .into_any_element()
    }
}

impl Render for PaletteView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let background = cx.theme().background;
        let foreground = cx.theme().foreground;
        let border = cx.theme().border;
        let popover = cx.theme().popover;
        let header = self.render_header(cx);
        let body = self.render_body(cx);
        let footer = self.render_footer(cx);
        let modal = self.modal.clone();
        let toast = self.toast.clone();

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(background)
            .text_color(foreground)
            .track_focus(&self.focus_handle)
            .capture_key_down(cx.listener(Self::on_key_down))
            .child(header)
            .child(body)
            .child(footer)
            .when_some(toast, |this, (message, _)| {
                this.child(
                    div()
                        .absolute()
                        .bottom_4()
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .px_3()
                                .py_1()
                                .rounded_md()
                                .bg(popover)
                                .border_1()
                                .border_color(border)
                                .text_sm()
                                .child(message),
                        ),
                )
            })
            .when_some(modal, |this, modal| {
                this.child(self.render_modal(modal, cx))
            })
    }
}

pub fn open_palette(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    let width = px(760.0);
    let height = px(520.0);
    let (x, y) = cx
        .primary_display()
        .map(|display| {
            let bounds = display.visible_bounds();
            let x = bounds.origin.x + (bounds.size.width - width) / 2.0;
            let y = bounds.origin.y + px(120.0);
            (x, y)
        })
        .unwrap_or((px(100.0), px(100.0)));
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
        window_background: WindowBackgroundAppearance::Opaque,
        is_resizable: false,
        is_minimizable: false,
        focus: true,
        show: true,
        window_min_size: Some(size(width, height)),
        ..Default::default()
    };
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
    open_window(options, cx, |window, cx| {
        cx.new(|cx| PaletteView::new(window, cx))
    })
    .detach_and_log_err(cx);
}
