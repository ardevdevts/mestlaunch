use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::core::frecency::FrecencyStore;
use crate::core::hotkey::{Hotkey, HotkeyBinding, HotkeyTarget};
use crate::core::{Entry, EntryKind};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_launcher_hotkey")]
    pub launcher_hotkey: Hotkey,
    #[serde(default)]
    pub aliases: HashMap<String, String>,
    #[serde(default)]
    pub entry_hotkeys: HashMap<String, Hotkey>,
    #[serde(default)]
    pub favorites: Vec<String>,
    #[serde(default)]
    pub disabled_entries: HashSet<String>,
    #[serde(default)]
    pub disabled_kinds: HashSet<EntryKind>,
    #[serde(default)]
    pub frecency: FrecencyStore,
}

fn default_launcher_hotkey() -> Hotkey {
    Hotkey::parse("alt+space").expect("default launcher hotkey is valid")
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            launcher_hotkey: default_launcher_hotkey(),
            aliases: HashMap::new(),
            entry_hotkeys: HashMap::new(),
            favorites: Vec::new(),
            disabled_entries: HashSet::new(),
            disabled_kinds: HashSet::new(),
            frecency: FrecencyStore::default(),
        }
    }
}

impl Settings {
    pub fn is_entry_disabled(&self, entry: &Entry) -> bool {
        if entry.is_query_driven() {
            return false;
        }
        self.disabled_kinds.contains(&entry.kind)
            || self.disabled_entries.contains(&entry.preference_key)
    }

    pub fn is_favorite(&self, preference_key: &str) -> bool {
        self.favorites.iter().any(|key| key == preference_key)
    }

    pub fn toggle_favorite(&mut self, preference_key: &str) {
        if let Some(index) = self
            .favorites
            .iter()
            .position(|key| key == preference_key)
        {
            self.favorites.remove(index);
        } else {
            self.favorites.push(preference_key.to_string());
        }
    }

    pub fn toggle_disabled(&mut self, preference_key: &str) {
        if !self.disabled_entries.remove(preference_key) {
            self.disabled_entries.insert(preference_key.to_string());
        }
    }

    pub fn bindings(&self) -> Vec<HotkeyBinding> {
        let mut bindings = vec![HotkeyBinding {
            hotkey: self.launcher_hotkey.clone(),
            target: HotkeyTarget::ToggleLauncher,
        }];
        for (key, hotkey) in &self.entry_hotkeys {
            bindings.push(HotkeyBinding {
                hotkey: hotkey.clone(),
                target: HotkeyTarget::OpenEntry(key.clone()),
            });
        }
        bindings
    }
}
