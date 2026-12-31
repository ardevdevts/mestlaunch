use std::any::Any;
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::core::clipboard::{ClipboardItem, ClipboardKind, ClipboardStore};
use crate::core::fuzzy::normalize_alias;
use crate::core::hotkey::{find_conflict, Hotkey, HotkeyBinding, HotkeyTarget};
use crate::core::ranking::{group_sections, rank_entries, Section};
use crate::core::settings::Settings;
use crate::core::{
    Command, CommandView, CurrencyRates, Entry, EntryKind, EntryPayload, Feature, FeatureContext,
};
use crate::features;
use crate::features::calculator::history::CalculatorHistory;
use crate::features::files::index::FileIndexService;
use crate::features::files::FilesFeature;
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
    SetQuery(String),
    OpenCalculatorHistory,
}

pub struct AppCore {
    pub settings: Settings,
    pub features: Vec<Box<dyn Feature>>,
    pub clipboard: ClipboardStore,
    pub currency: Arc<RwLock<CurrencyRates>>,
    pub calculator_history: CalculatorHistory,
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
        let mut rates = CurrencyRates::fallback();
        if let Some(cached) = storage::load_currency_rates() {
            rates.merge(&cached);
        }
        let currency = Arc::new(RwLock::new(rates));
        if !crate::runtime::is_agent() && !rune::is_headless() {
            spawn_currency_refresh(currency.clone());
        }
        let mut calculator_history = storage::load_calculator_history();
        calculator_history.prune(now_secs());
        let core = Self {
            settings,
            features: features::builtin_features(),
            clipboard,
            currency,
            calculator_history,
        };
        if !removed.is_empty() || !missing.is_empty() {
            core.save_clipboard();
        }
        core
    }

    pub fn refresh_currency_rates(&self) {
        if crate::runtime::is_agent() || rune::is_headless() {
            return;
        }
        spawn_currency_refresh(self.currency.clone());
    }

    pub fn record_calculation(&mut self, expression: &str, answer: &str, raw: &str) {
        self.calculator_history
            .record(expression, answer, raw, now_secs());
        if let Err(error) = storage::save_calculator_history(&self.calculator_history) {
            eprintln!("mestlauch: failed to save calculator history: {error}");
        }
    }

    pub fn remove_calculator_history(&mut self, index: usize) -> bool {
        if self.calculator_history.remove(index) {
            if let Err(error) = storage::save_calculator_history(&self.calculator_history) {
                eprintln!("mestlauch: failed to save calculator history: {error}");
            }
            true
        } else {
            false
        }
    }

    pub fn clear_calculator_history(&mut self) {
        self.calculator_history.clear();
        if let Err(error) = storage::save_calculator_history(&self.calculator_history) {
            eprintln!("mestlauch: failed to save calculator history: {error}");
        }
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

    pub(super) fn files_index(&self) -> Option<&Arc<FileIndexService>> {
        self.features
            .iter()
            .find_map(|feature| {
                (feature.as_ref() as &dyn Any).downcast_ref::<FilesFeature>()
            })
            .map(FilesFeature::index)
    }

    pub fn all_entries(&self, query: &str) -> Vec<Entry> {
        let ctx = FeatureContext {
            settings: &self.settings,
            now: now_secs(),
            currency: &self.currency,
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

fn spawn_currency_refresh(currency: Arc<RwLock<CurrencyRates>>) {
    std::thread::spawn(move || {
        let mut updated = CurrencyRates::default();
        let mut any = false;
        if let Ok(json) = crate::platform::http_get("https://open.er-api.com/v6/latest/USD") {
            if updated.apply_open_er_api_json(&json).is_ok() {
                any = true;
            }
        }
        if let Ok(json) = crate::platform::http_get(
            "https://api.coingecko.com/api/v3/simple/price?ids=bitcoin,ethereum,solana,ripple,cardano,dogecoin,litecoin,bitcoin-cash,polkadot,avalanche-2,chainlink,tether,usd-coin&vs_currencies=usd",
        ) {
            if updated.apply_coingecko_json(&json).is_ok() {
                any = true;
            }
        }
        if !any {
            return;
        }
        let snapshot = {
            let mut guard = currency.write().unwrap_or_else(|error| error.into_inner());
            guard.merge(&updated);
            guard.clone()
        };
        let _ = crate::storage::save_currency_rates(&snapshot);
    });
}
