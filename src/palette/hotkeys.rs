use rune::{Shortcut, Tx};

use crate::app::now_secs;
use crate::core::hotkey::{Hotkey, HotkeyTarget};
use crate::core::{ActionCommand, EntryKind};

use super::PaletteView;

fn rune_shortcut(hotkey: &Hotkey) -> Result<Shortcut, String> {
    hotkey
        .display()
        .parse::<Shortcut>()
        .map_err(|error| format!("{}: {error}", hotkey.display()))
}

fn slug(value: &str) -> String {
    let mut out = String::new();
    let mut pending_dash = false;
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            pending_dash = false;
        } else if !out.is_empty() && !pending_dash {
            out.push('-');
            pending_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "shortcut".to_string()
    } else {
        out
    }
}

/// Stable, readable GlobalShortcuts portal id. The chord is part of the id so
/// KDE treats a changed binding as a new shortcut and prompts to rebind it;
/// KDE ignores `preferred_trigger` for shortcut ids it has already seen.
fn portal_shortcut_id(target: &HotkeyTarget, shortcut: &Shortcut) -> String {
    let target = match target {
        HotkeyTarget::ToggleLauncher => "launcher".to_string(),
        HotkeyTarget::RunCommand(command_id) => format!("command-{}", slug(command_id)),
        HotkeyTarget::OpenEntry(preference_key) => format!("entry-{}", slug(preference_key)),
    };
    format!("{target}-{}", slug(&shortcut.to_string()))
}

impl PaletteView {
    pub(super) fn reload_hotkeys(&mut self, _tx: &mut Tx) {
        for id in self.hotkeys.drain(..) {
            let _ = self.app_handle.unregister_shortcut(id);
        }
        self.hotkey_targets.clear();
        self.hotkey_errors.clear();
        if crate::runtime::is_agent() || !self.runtime_services {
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
                let shortcut = match rune_shortcut(&candidate) {
                    Ok(shortcut) => shortcut,
                    Err(error) => {
                        self.hotkey_errors.push(error);
                        continue;
                    }
                };
                let portal_id =
                    portal_shortcut_id(&HotkeyTarget::ToggleLauncher, &shortcut);
                match self.app_handle.register_shortcut_named(
                    shortcut,
                    portal_id,
                    "Open Launcher",
                    |s, tx| {
                        s.on_hotkey_event(0, tx);
                    },
                ) {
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
            let shortcut = match rune_shortcut(&binding.hotkey) {
                Ok(shortcut) => shortcut,
                Err(error) => {
                    self.hotkey_errors.push(error);
                    continue;
                }
            };
            let portal_id = portal_shortcut_id(&binding.target, &shortcut);
            match self.app_handle.register_shortcut_named(
                shortcut,
                portal_id,
                label.clone(),
                move |s, tx| {
                    s.on_hotkey_event(event_id, tx);
                },
            ) {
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
    }

    pub(super) fn on_hotkey_event(&mut self, event_id: u32, tx: &mut Tx) {
        let Some(target) = self.hotkey_targets.get(&event_id).cloned() else {
            return;
        };
        match target {
            HotkeyTarget::ToggleLauncher => {
                if self.visible && self.palette_focused {
                    self.hide(tx);
                } else {
                    self.show(tx);
                }
            }
            HotkeyTarget::OpenEntry(preference_key) => {
                if let Some(entry) = self.core.entry_by_preference_key(&preference_key) {
                    let action = ActionCommand::OpenEntry(entry.id.clone());
                    let now = now_secs();
                    let effects = self.core.execute(&action, "", now);
                    self.apply_effects(effects, tx);
                }
            }
            HotkeyTarget::RunCommand(command_id) => {
                let action = ActionCommand::RunCommand(command_id);
                let now = now_secs();
                let effects = self.core.execute(&action, "", now);
                self.apply_effects(effects, tx);
            }
        }
    }
}
