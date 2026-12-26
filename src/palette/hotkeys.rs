use gpui_kit::*;

use crate::app::now_secs;
use crate::core::hotkey::{Hotkey, HotkeyTarget};
use crate::core::{ActionCommand, EntryKind};
use crate::platform::GlobalHotkey;

use super::PaletteView;

impl PaletteView {
    pub(super) fn reload_hotkeys(&mut self, cx: &mut Context<Self>) {
        self.hotkeys.clear();
        self.hotkey_targets.clear();
        self.hotkey_errors.clear();
        if crate::runtime::is_agent() {
            cx.notify();
            return;
        }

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

    pub(super) fn on_hotkey_event(&mut self, event_id: u32, window: &mut Window, cx: &mut Context<Self>) {
        eprintln!("DBG on_hotkey_event id={} visible={} active={}", event_id, self.visible, window.is_window_active());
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
}
