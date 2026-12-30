use gpui_kit::component::input::InputEvent;
use gpui_kit::*;

use crate::app::now_secs;
use crate::core::hotkey::{is_modifier_key, Hotkey, HotkeyModifiers, HotkeyTarget};
use crate::core::SettingsTab;
use crate::core::{ActionCommand, EntryPayload};

use super::{ModalState, PaletteView};

impl PaletteView {
    pub(super) fn install_subscriptions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            let mut subscriptions = Vec::new();
            subscriptions.push(cx.subscribe_in(
                &self.search_input,
                window,
                |this: &mut Self, state, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.query = state.read(cx).value().to_string();
                        if this.clipboard_open {
                            this.clipboard_selected = 0;
                            this.refresh_clipboard_items();
                        } else {
                            this.selected = 0;
                            this.refresh_results();
                        }
                        this.sync_compact_layout(window, cx);
                        cx.notify();
                    }
                },
            ));
            subscriptions.push(cx.subscribe_in(
                &self.action_search_input,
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
                if crate::runtime::is_agent() {
                    return;
                }
                if window.is_window_active() {
                    this.has_been_active = true;
                } else if this.visible && this.has_been_active {
                    this.hide(window, cx);
                }
            }));
            subscriptions.push(cx.observe_window_bounds(window, |this, window, cx| {
                if !this.window_position_ready {
                    return;
                }
                let origin = window.bounds().origin;
                if this.window_origin == Some(origin) {
                    return;
                }
                let moved = this.window_origin.is_some();
                this.window_origin = Some(origin);
                if moved {
                    this.core.settings.window_position =
                        Some([origin.x.as_f32(), origin.y.as_f32()]);
                    this.schedule_window_position_save(window, cx);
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
                let ctrl_alt = modifiers.control && modifiers.alt && !modifiers.platform;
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
                        let compact = view.compact_empty_state();
                        match key {
                            "escape" => {
                                if !view.query.is_empty() {
                                    view.query.clear();
                                    view.search_input
                                        .update(cx, |state, cx| state.set_value("", window, cx));
                                    view.selected = 0;
                                    view.refresh_results();
                                    view.sync_compact_layout(window, cx);
                                    cx.notify();
                                } else {
                                    view.hide(window, cx);
                                }
                                handled = true;
                            }
                            "up" if !compact => {
                                view.move_selection(-1, cx);
                                handled = true;
                            }
                            "down" if !compact => {
                                view.move_selection(1, cx);
                                handled = true;
                            }
                            "enter" if ctrl && shift => {
                                handled = view.calculator_copy_calculation(window, cx);
                            }
                            "enter" if ctrl && !shift => {
                                handled = view.calculator_put_in_search(window, cx);
                            }
                            "enter" if !modifiers.modified() && !compact => {
                                view.confirm_selected(window, cx);
                                handled = true;
                            }
                            "c" if ctrl_alt && shift => {
                                handled = view.calculator_copy_calculation(window, cx);
                            }
                            "c" if ctrl_alt && !shift => {
                                handled = view.calculator_copy_unformatted(window, cx);
                            }
                            "k" if ctrl && !shift && !compact => {
                                view.open_action_panel(window, cx);
                                handled = true;
                            }
                            "f" if ctrl && !shift && !compact => {
                                view.toggle_favorite_selection(window, cx);
                                handled = true;
                            }
                            "," if ctrl && !shift => {
                                view.open_settings_window(SettingsTab::General, window, cx);
                                handled = true;
                            }
                            "o" if ctrl && shift && !compact => {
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
        self._subscriptions = subscriptions;
    }

    pub(super) fn handle_modal_key(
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
            ModalState::CalculatorHistory { .. } => {
                match key {
                    "escape" => {
                        self.close_calculator_history(window, cx);
                        cx.stop_propagation();
                        window.prevent_default();
                    }
                    "up" => {
                        self.move_calculator_history_selection(-1, cx);
                        cx.stop_propagation();
                        window.prevent_default();
                    }
                    "down" => {
                        self.move_calculator_history_selection(1, cx);
                        cx.stop_propagation();
                        window.prevent_default();
                    }
                    "enter" if modifiers.control && !modifiers.shift => {
                        self.put_calculator_history_in_search(window, cx);
                        cx.stop_propagation();
                        window.prevent_default();
                    }
                    "enter" if !modifiers.modified() => {
                        self.confirm_calculator_history(window, cx);
                        cx.stop_propagation();
                        window.prevent_default();
                    }
                    "delete" | "backspace" => {
                        self.delete_calculator_history_entry(window, cx);
                        cx.stop_propagation();
                        window.prevent_default();
                    }
                    "x" if modifiers.control && modifiers.shift => {
                        self.clear_calculator_history(window, cx);
                        cx.stop_propagation();
                        window.prevent_default();
                    }
                    _ => {}
                }
                return;
            }
        }
    }

    pub(super) fn on_settings_key_down(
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

    pub(super) fn on_key_down(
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

        let compact = self.compact_empty_state();
        match key {
            "escape" => {
                if !self.query.is_empty() {
                    self.query.clear();
                    self.search_input
                        .update(cx, |state, cx| state.set_value("", window, cx));
                    self.selected = 0;
                    self.refresh_results();
                    self.sync_compact_layout(window, cx);
                    cx.notify();
                } else {
                    self.hide(window, cx);
                }
                cx.stop_propagation();
                window.prevent_default();
            }
            "up" if !compact => {
                self.move_selection(-1, cx);
                cx.stop_propagation();
                window.prevent_default();
            }
            "down" if !compact => {
                self.move_selection(1, cx);
                cx.stop_propagation();
                window.prevent_default();
            }
            "enter" if modifiers.control && modifiers.shift => {
                if self.calculator_copy_calculation(window, cx) {
                    cx.stop_propagation();
                    window.prevent_default();
                }
            }
            "enter" if modifiers.control && !modifiers.alt && !modifiers.shift => {
                if self.calculator_put_in_search(window, cx) {
                    cx.stop_propagation();
                    window.prevent_default();
                }
            }
            "enter" if !modifiers.modified() && !compact => {
                self.confirm_selected(window, cx);
                cx.stop_propagation();
                window.prevent_default();
            }
            "c" if modifiers.control && modifiers.alt && modifiers.shift => {
                if self.calculator_copy_calculation(window, cx) {
                    cx.stop_propagation();
                    window.prevent_default();
                }
            }
            "c" if modifiers.control && modifiers.alt && !modifiers.shift => {
                if self.calculator_copy_unformatted(window, cx) {
                    cx.stop_propagation();
                    window.prevent_default();
                }
            }
            "k" if modifiers.control && !compact => {
                self.open_action_panel(window, cx);
                cx.stop_propagation();
                window.prevent_default();
            }
            "f" if modifiers.control && !compact => {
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
            "o" if modifiers.control && modifiers.shift && !compact => {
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
}
