use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::core::frecency::FrecencyStore;
use crate::core::path::{normalize_path, path_key};
use crate::core::hotkey::{Hotkey, HotkeyBinding, HotkeyTarget};
use crate::core::{Entry, EntryKind};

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmojiSkinTone {
    #[default]
    Default,
    Light,
    MediumLight,
    Medium,
    MediumDark,
    Dark,
}

impl EmojiSkinTone {
    pub const ALL: [EmojiSkinTone; 6] = [
        EmojiSkinTone::Default,
        EmojiSkinTone::Light,
        EmojiSkinTone::MediumLight,
        EmojiSkinTone::Medium,
        EmojiSkinTone::MediumDark,
        EmojiSkinTone::Dark,
    ];

    pub fn label(self) -> &'static str {
        match self {
            EmojiSkinTone::Default => "Default",
            EmojiSkinTone::Light => "Light",
            EmojiSkinTone::MediumLight => "Medium-Light",
            EmojiSkinTone::Medium => "Medium",
            EmojiSkinTone::MediumDark => "Medium-Dark",
            EmojiSkinTone::Dark => "Dark",
        }
    }

    pub fn display_label(self) -> &'static str {
        match self {
            EmojiSkinTone::Default => "Default",
            EmojiSkinTone::Light => "🏻 Light",
            EmojiSkinTone::MediumLight => "🏼 Medium-Light",
            EmojiSkinTone::Medium => "🏽 Medium",
            EmojiSkinTone::MediumDark => "🏾 Medium-Dark",
            EmojiSkinTone::Dark => "🏿 Dark",
        }
    }

    pub fn index(self) -> Option<usize> {
        match self {
            EmojiSkinTone::Default => None,
            EmojiSkinTone::Light => Some(0),
            EmojiSkinTone::MediumLight => Some(1),
            EmojiSkinTone::Medium => Some(2),
            EmojiSkinTone::MediumDark => Some(3),
            EmojiSkinTone::Dark => Some(4),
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
    #[serde(default = "default_window_blur_sigma")]
    pub window_blur_sigma: f32,
    #[serde(default = "default_window_opacity")]
    pub window_opacity: f32,
    #[serde(default = "default_window_radius")]
    pub window_radius: f32,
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
    #[serde(default)]
    pub emoji_skin_tone: EmojiSkinTone,
    #[serde(default = "default_files_scopes")]
    pub files_scopes: Vec<PathBuf>,
    #[serde(default)]
    pub files_ignore_patterns: Vec<String>,
    #[serde(default)]
    pub files_include_hidden: bool,
    #[serde(default)]
    pub files_ignore_code_files: bool,
    #[serde(default)]
    pub files_ignore_sdk_folders: bool,
    #[serde(default = "default_true")]
    pub files_inline_in_root: bool,
    #[serde(default = "default_files_max_results")]
    pub files_max_results: usize,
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

fn default_window_blur_sigma() -> f32 {
    16.0
}

fn default_window_opacity() -> f32 {
    0.85
}

fn default_window_radius() -> f32 {
    16.0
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

pub fn default_files_scopes() -> Vec<PathBuf> {
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME");

    home.filter(|value| !value.is_empty())
        .map(|value| vec![normalize_path(&PathBuf::from(value))])
        .unwrap_or_default()
}

fn default_files_max_results() -> usize {
    50
}

fn normalize_files_scopes(scopes: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for scope in scopes {
        let normalized = normalize_path(scope);
        if normalized.as_os_str().is_empty() {
            continue;
        }
        if seen.insert(path_key(&normalized)) {
            out.push(normalized);
        }
    }
    out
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
            window_blur_sigma: default_window_blur_sigma(),
            window_opacity: default_window_opacity(),
            window_radius: default_window_radius(),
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
            emoji_skin_tone: EmojiSkinTone::default(),
            files_scopes: default_files_scopes(),
            files_ignore_patterns: Vec::new(),
            files_include_hidden: false,
            files_ignore_code_files: false,
            files_ignore_sdk_folders: false,
            files_inline_in_root: default_true(),
            files_max_results: default_files_max_results(),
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
        self.window_blur_sigma = if self.window_blur_sigma.is_finite() {
            self.window_blur_sigma.clamp(0.0, 64.0)
        } else {
            default_window_blur_sigma()
        };
        self.window_opacity = if self.window_opacity.is_finite() {
            self.window_opacity.clamp(0.0, 1.0)
        } else {
            default_window_opacity()
        };
        self.window_radius = if self.window_radius.is_finite() {
            self.window_radius.clamp(0.0, 32.0)
        } else {
            default_window_radius()
        };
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
        self.files_scopes = normalize_files_scopes(&self.files_scopes);
        self.files_ignore_patterns = self
            .files_ignore_patterns
            .iter()
            .map(|pattern| pattern.trim().to_string())
            .filter(|pattern| !pattern.is_empty())
            .collect();
        self.files_max_results = self.files_max_results.clamp(10, 200);
    }

    pub fn reset_files_settings(&mut self) {
        self.files_scopes = default_files_scopes();
        self.files_ignore_patterns.clear();
        self.files_include_hidden = false;
        self.files_ignore_code_files = false;
        self.files_ignore_sdk_folders = false;
        self.files_inline_in_root = default_true();
        self.files_max_results = default_files_max_results();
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
