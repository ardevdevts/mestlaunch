use std::time::{SystemTime, UNIX_EPOCH};

use crate::core::clipboard::{ClipboardItem, ClipboardKind, ClipboardStore};
use crate::core::fuzzy::normalize_alias;
use crate::core::hotkey::{find_conflict, Hotkey, HotkeyBinding, HotkeyTarget};
use crate::core::ranking::{group_sections, rank_entries, Section};
use crate::core::settings::Settings;
use crate::core::{
    Command, CommandView, Entry, EntryKind, EntryPayload, Feature, FeatureContext,
};
use crate::features;
use crate::storage;

mod actions;
mod clipboard;
mod clipboard_actions;
mod execute;

use clipboard::cleanup_clipboard_files;

pub fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64())
        .unwrap_or(0.0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    OpenView(CommandView),
    ClosePalette,
    Quit,
    Toast(String),
    RefreshHotkeys,
    RefreshEntries,
    RefreshClipboard,
    PasteIntoPrevious,
}

pub struct AppCore {
    pub settings: Settings,
    pub features: Vec<Box<dyn Feature>>,
    pub clipboard: ClipboardStore,
}

impl AppCore {
    pub fn new() -> Self {
        let settings = storage::load_settings();
        let mut clipboard = storage::load_clipboard();
        let removed = clipboard.prune(
            settings.clipboard_max_items,
            settings.clipboard_retention_days,
            now_secs(),
        );
        for item in &removed {
            cleanup_clipboard_files(item);
        }
        let missing: Vec<ClipboardItem> = clipboard
            .items
            .iter()
            .filter(|item| {
                item.kind == ClipboardKind::Image
                    && item
                        .image_file
                        .as_deref()
                        .map(|file| !storage::clipboard_images_dir().join(file).exists())
                        .unwrap_or(true)
            })
            .cloned()
            .collect();
        for item in &missing {
            cleanup_clipboard_files(item);
            clipboard.remove(&item.id);
        }
        let core = Self {
            settings,
            features: features::builtin_features(),
            clipboard,
        };
        if !removed.is_empty() || !missing.is_empty() {
            core.save_clipboard();
        }
        core
    }

    pub fn bindings(&self) -> Vec<HotkeyBinding> {
        let mut bindings = self.settings.bindings();
        for command in self.all_commands() {
            let key = format!("cmd:{}", command.id);
            if self.settings.entry_hotkeys.contains_key(&key)
                || self.settings.cleared_hotkeys.contains(&key)
            {
                continue;
            }
            if let Some(hotkey) = command.default_hotkey.clone() {
                bindings.push(HotkeyBinding {
                    hotkey,
                    target: HotkeyTarget::RunCommand(command.id.clone()),
                });
            }
        }
        bindings
    }

    pub fn save(&self) {
        if let Err(error) = storage::save_settings(&self.settings) {
            eprintln!("mestlauch: failed to save settings: {error}");
        }
    }

    pub fn all_commands(&self) -> Vec<Command> {
        self.features
            .iter()
            .flat_map(|feature| feature.commands())
            .collect()
    }

    pub fn command_by_id(&self, id: &str) -> Option<Command> {
        self.all_commands().into_iter().find(|command| command.id == id)
    }

    pub fn all_entries(&self, query: &str) -> Vec<Entry> {
        let ctx = FeatureContext {
            settings: &self.settings,
            now: now_secs(),
        };
        let mut entries = Vec::new();
        for command in self.all_commands() {
            let mut entry = Entry::new(
                format!("cmd:{}", command.id),
                command.title.clone(),
                EntryKind::Command,
                command.icon,
                EntryPayload::Command {
                    command_id: command.id.clone(),
                },
            )
            .preference_key(format!("cmd:{}", command.id));
            if let Some(subtitle) = command.subtitle.clone() {
                entry = entry.subtitle(subtitle);
            }
            if !command.keywords.is_empty() {
                let keywords: Vec<&str> = command.keywords.iter().map(String::as_str).collect();
                entry = entry.keywords(&keywords);
            }
            entries.push(entry);
        }
        for feature in &self.features {
            entries.extend(feature.entries(query, &ctx));
        }
        entries
    }

    pub fn search(&self, query: &str, now: f64) -> Vec<Section> {
        let entries = self.all_entries(query);
        let ranked = rank_entries(&entries, query, &self.settings, now);
        group_sections(ranked)
    }

    pub fn settings_entries(&self) -> Vec<Entry> {
        let mut entries = self.all_entries("");
        entries.sort_by(|a, b| {
            a.kind
                .descriptor()
                .rank_priority
                .cmp(&b.kind.descriptor().rank_priority)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        entries
    }

    pub fn entry_by_preference_key(&self, key: &str) -> Option<Entry> {
        self.all_entries("")
            .into_iter()
            .find(|entry| entry.preference_key == key)
    }

    pub(super) fn entry_by_id(&self, id: &str) -> Option<Entry> {
        self.all_entries("")
            .into_iter()
            .find(|entry| entry.id == id)
    }

    pub fn set_alias(&mut self, preference_key: &str, alias: &str) {
        let alias = normalize_alias(alias);
        if alias.is_empty() {
            self.settings.aliases.remove(preference_key);
        } else {
            self.settings
                .aliases
                .insert(preference_key.to_string(), alias);
        }
        self.save();
    }

    pub fn set_hotkey(&mut self, preference_key: &str, hotkey: Hotkey) {
        self.settings
            .entry_hotkeys
            .insert(preference_key.to_string(), hotkey);
        self.save();
    }

    pub fn set_launcher_hotkey(&mut self, hotkey: Hotkey) {
        self.settings.launcher_hotkey = hotkey;
        self.save();
    }

    pub fn conflict_for(&self, hotkey: &Hotkey, target: &HotkeyTarget) -> Option<String> {
        let bindings = self.bindings();
        let conflict = find_conflict(&bindings, hotkey, target)?;
        Some(match &conflict.target {
            HotkeyTarget::ToggleLauncher => "Open Launcher".to_string(),
            HotkeyTarget::RunCommand(id) => self
                .command_by_id(id)
                .map(|command| command.title)
                .unwrap_or_else(|| id.clone()),
            HotkeyTarget::OpenEntry(key) => self
                .entry_by_preference_key(key)
                .map(|entry| entry.name)
                .unwrap_or_else(|| key.clone()),
        })
    }
}

impl Default for AppCore {
    fn default() -> Self {
        Self::new()
    }
}
