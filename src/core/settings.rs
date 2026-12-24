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
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,
    #[serde(default = "default_font_size")]
    pub font_size: f32,
    #[serde(default = "default_font_weight")]
    pub font_weight: u16,
    #[serde(default = "default_font_family")]
    pub font_family: String,
}

fn default_launcher_hotkey() -> Hotkey {
    Hotkey::parse("alt+space").expect("default launcher hotkey is valid")
}

fn default_ui_scale() -> f32 {
    1.0
}

fn default_font_size() -> f32 {
    16.0
}

fn default_font_weight() -> u16 {
    400
}

fn default_font_family() -> String {
    "Segoe UI".to_string()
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
            ui_scale: default_ui_scale(),
            font_size: default_font_size(),
            font_weight: default_font_weight(),
            font_family: default_font_family(),
        }
    }
}

impl Settings {
    pub fn clamp_appearance(&mut self) {
        self.ui_scale = self.ui_scale.clamp(0.7, 1.5);
        self.font_size = self.font_size.clamp(10.0, 24.0);
        self.font_weight = self.font_weight.clamp(100, 900);
        if self.font_family.trim().is_empty() {
            self.font_family = default_font_family();
        }
    }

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
