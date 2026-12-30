use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::core::frecency::FrecencyStore;
use crate::core::hotkey::{Hotkey, HotkeyBinding, HotkeyTarget};
use crate::core::{Entry, EntryKind};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundMaterial {
    #[default]
    Acrylic,
    Mica,
    MicaAlt,
    None,
}

impl BackgroundMaterial {
    pub const ALL: [BackgroundMaterial; 4] = [
        BackgroundMaterial::Acrylic,
        BackgroundMaterial::Mica,
        BackgroundMaterial::MicaAlt,
        BackgroundMaterial::None,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BackgroundMaterial::Acrylic => "Acrylic",
            BackgroundMaterial::Mica => "Mica",
            BackgroundMaterial::MicaAlt => "Mica Alt",
            BackgroundMaterial::None => "None",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecimalSeparator {
    #[default]
    System,
    Dot,
    Comma,
}

impl DecimalSeparator {
    pub const ALL: [DecimalSeparator; 3] = [
        DecimalSeparator::System,
        DecimalSeparator::Dot,
        DecimalSeparator::Comma,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DecimalSeparator::System => "System",
            DecimalSeparator::Dot => ".",
            DecimalSeparator::Comma => ",",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipboardPrimaryAction {
    #[default]
    Paste,
    Copy,
}

impl ClipboardPrimaryAction {
    pub const ALL: [ClipboardPrimaryAction; 2] = [
        ClipboardPrimaryAction::Paste,
        ClipboardPrimaryAction::Copy,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ClipboardPrimaryAction::Paste => "Paste to Active App",
            ClipboardPrimaryAction::Copy => "Copy to Clipboard",
        }
    }
}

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
    #[serde(default)]
    pub background_material: BackgroundMaterial,
    #[serde(default = "default_background_opacity")]
    pub background_opacity: f32,
    #[serde(default = "default_window_width")]
    pub window_width: f32,
    #[serde(default = "default_window_height")]
    pub window_height: f32,
    #[serde(default)]
    pub window_position: Option<[f32; 2]>,
    #[serde(default)]
    pub compact_empty_state: bool,
    #[serde(default = "default_true")]
    pub clipboard_enabled: bool,
    #[serde(default = "default_clipboard_max_items")]
    pub clipboard_max_items: usize,
    #[serde(default)]
    pub clipboard_retention_days: u32,
    #[serde(default = "default_true")]
    pub clipboard_capture_images: bool,
    #[serde(default = "default_true")]
    pub clipboard_ignore_confidential: bool,
    #[serde(default)]
    pub clipboard_ignored_apps: Vec<String>,
    #[serde(default)]
    pub clipboard_prefer_plain_text: bool,
    #[serde(default)]
    pub clipboard_primary_action: ClipboardPrimaryAction,
    #[serde(default)]
    pub cleared_hotkeys: HashSet<String>,
    #[serde(default)]
    pub calculator_decimal_separator: DecimalSeparator,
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
    if cfg!(windows) {
        "Segoe UI".to_string()
    } else if cfg!(target_os = "linux") {
        "Noto Sans".to_string()
    } else {
        "Sans".to_string()
    }
}

fn default_background_opacity() -> f32 {
    0.7
}

fn default_window_width() -> f32 {
    860.0
}

fn default_window_height() -> f32 {
    600.0
}

fn default_true() -> bool {
    true
}

fn default_clipboard_max_items() -> usize {
    200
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
            background_material: BackgroundMaterial::default(),
            background_opacity: default_background_opacity(),
            window_width: default_window_width(),
            window_height: default_window_height(),
            window_position: None,
            compact_empty_state: false,
            clipboard_enabled: default_true(),
            clipboard_max_items: default_clipboard_max_items(),
            clipboard_retention_days: 0,
            clipboard_capture_images: default_true(),
            clipboard_ignore_confidential: default_true(),
            clipboard_ignored_apps: Vec::new(),
            clipboard_prefer_plain_text: false,
            clipboard_primary_action: ClipboardPrimaryAction::default(),
            cleared_hotkeys: HashSet::new(),
            calculator_decimal_separator: DecimalSeparator::default(),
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
        self.background_opacity = self.background_opacity.clamp(0.3, 1.0);
        self.window_width = self.window_width.clamp(480.0, 1600.0);
        self.window_height = self.window_height.clamp(240.0, 1200.0);
        if self
            .window_position
            .is_some_and(|[x, y]| !x.is_finite() || !y.is_finite())
        {
            self.window_position = None;
        }
        self.clipboard_max_items = self.clipboard_max_items.clamp(10, 2000);
        self.clipboard_retention_days = self.clipboard_retention_days.min(3650);
        self.clipboard_ignored_apps = self
            .clipboard_ignored_apps
            .iter()
            .map(|app| app.trim().to_string())
            .filter(|app| !app.is_empty())
            .collect();
    }

    pub fn is_app_ignored(&self, app: &str) -> bool {
        let app = app.trim();
        self.clipboard_ignored_apps
            .iter()
            .any(|ignored| ignored.eq_ignore_ascii_case(app))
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
