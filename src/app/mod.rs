use std::time::{SystemTime, UNIX_EPOCH};

use crate::core::fuzzy::normalize_alias;
use crate::core::hotkey::{find_conflict, Hotkey, HotkeyTarget};
use crate::core::ranking::{group_sections, rank_entries, Section};
use crate::core::settings::Settings;
use crate::core::{
    ActionCommand, ActionSpec, Command, CommandView, Entry, EntryKind, EntryPayload, Feature,
    FeatureContext, Icon, SystemActionKind,
};
use crate::features;
use crate::features::web_search;
use crate::platform;
use crate::storage;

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
}

pub struct AppCore {
    pub settings: Settings,
    pub features: Vec<Box<dyn Feature>>,
}

impl AppCore {
    pub fn new() -> Self {
        Self {
            settings: storage::load_settings(),
            features: features::builtin_features(),
        }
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

    fn entry_by_id(&self, id: &str) -> Option<Entry> {
        self.all_entries("")
            .into_iter()
            .find(|entry| entry.id == id)
    }

    pub fn actions_for(&self, entry: &Entry, now: f64) -> Vec<ActionSpec> {
        let ctx = FeatureContext {
            settings: &self.settings,
            now,
        };
        let mut actions = Vec::new();
        for feature in &self.features {
            actions.extend(feature.actions(entry, &ctx));
        }

        if !actions.iter().any(|action| action.primary) {
            let (title, command) = match &entry.payload {
                EntryPayload::Application { path } => (
                    "Open".to_string(),
                    ActionCommand::OpenApplication(path.clone()),
                ),
                EntryPayload::Command { command_id } => (
                    "Run Command".to_string(),
                    ActionCommand::RunCommand(command_id.clone()),
                ),
                EntryPayload::SystemAction { action } => (
                    entry.kind.descriptor().open_verb.to_string(),
                    ActionCommand::SystemAction(*action),
                ),
                EntryPayload::QueryResult { action } => (
                    entry.kind.descriptor().open_verb.to_string(),
                    action.clone(),
                ),
            };
            let dangerous = match &entry.payload {
                EntryPayload::Command { command_id } => command_id == "quit",
                EntryPayload::SystemAction { action } => {
                    matches!(action, SystemActionKind::LockScreen)
                }
                _ => false,
            };
            let mut primary = ActionSpec::new("entry.primary", title, "Actions", command)
                .shortcut("Enter")
                .icon(entry.icon)
                .primary();
            if dangerous {
                primary = primary.dangerous();
            }
            actions.insert(0, primary);
        }

        if let Some(position) = actions.iter().position(|action| action.primary) {
            if position > 0 {
                let primary = actions.remove(position);
                actions.insert(0, primary);
            }
        }

        if !entry.is_query_driven() {
            let key = entry.preference_key.clone();
            let title = entry.name.clone();
            let mut configure_children = vec![
                ActionSpec::new(
                    "configure.hotkey",
                    "Set Hotkey",
                    "Configure",
                    ActionCommand::SetHotkey {
                        preference_key: key.clone(),
                        title: title.clone(),
                    },
                )
                .icon(Icon::Keyboard),
                ActionSpec::new(
                    "configure.alias",
                    "Set Alias",
                    "Configure",
                    ActionCommand::SetAlias {
                        preference_key: key.clone(),
                        title: title.clone(),
                    },
                )
                .icon(Icon::Tag),
            ];
            if self.settings.entry_hotkeys.contains_key(&key) {
                configure_children.push(
                    ActionSpec::new(
                        "configure.clear-hotkey",
                        "Delete Hotkey",
                        "Configure",
                        ActionCommand::ClearHotkey {
                            preference_key: key.clone(),
                        },
                    )
                    .icon(Icon::Trash)
                    .dangerous(),
                );
            }
            if self.settings.aliases.contains_key(&key) {
                configure_children.push(
                    ActionSpec::new(
                        "configure.clear-alias",
                        "Delete Alias",
                        "Configure",
                        ActionCommand::ClearAlias {
                            preference_key: key.clone(),
                        },
                    )
                    .icon(Icon::Trash)
                    .dangerous(),
                );
            }
            actions.push(
                ActionSpec::new(
                    "configure",
                    "Configure Command",
                    "Configure",
                    ActionCommand::PopToRoot,
                )
                .icon(Icon::Sliders)
                .children(configure_children),
            );

            let favorite_title = if self.settings.is_favorite(&key) {
                "Remove from Favorites"
            } else {
                "Add to Favorites"
            };
            let favorite_icon = if self.settings.is_favorite(&key) {
                Icon::StarOff
            } else {
                Icon::Star
            };
            actions.push(
                ActionSpec::new(
                    "manage.favorite",
                    favorite_title,
                    "Manage",
                    ActionCommand::ToggleFavorite {
                        preference_key: key.clone(),
                    },
                )
                .shortcut("Ctrl+F")
                .icon(favorite_icon),
            );
            let disabled = self.settings.disabled_entries.contains(&key);
            let disable_action = ActionSpec::new(
                "manage.disable",
                if disabled { "Enable" } else { "Disable" },
                "Manage",
                ActionCommand::ToggleDisabled {
                    preference_key: key.clone(),
                },
            )
            .icon(if disabled { Icon::Eye } else { Icon::EyeOff });
            actions.push(if disabled {
                disable_action
            } else {
                disable_action.dangerous()
            });
            actions.push(
                ActionSpec::new(
                    "manage.reset",
                    "Reset Ranking",
                    "Manage",
                    ActionCommand::ResetRanking {
                        preference_key: key.clone(),
                    },
                )
                .icon(Icon::RotateCcw)
                .dangerous(),
            );
        }

        actions
    }

    pub fn execute(&mut self, action: &ActionCommand, query: &str, now: f64) -> Vec<Effect> {
        match action {
            ActionCommand::OpenEntry(entry_id) => {
                let Some(entry) = self.entry_by_id(entry_id) else {
                    return vec![Effect::Toast("Entry is no longer available".to_string())];
                };
                self.record_open(&entry, query, now);
                match entry.payload.clone() {
                    EntryPayload::Application { path } => {
                        match platform::open_path(&path) {
                            Ok(()) => vec![Effect::ClosePalette],
                            Err(error) => vec![Effect::Toast(error)],
                        }
                    }
                    EntryPayload::Command { command_id } => {
                        self.run_command(&command_id, query, now)
                    }
                    EntryPayload::SystemAction { action } => {
                        match platform::run_system_action(action) {
                            Ok(()) => vec![Effect::ClosePalette],
                            Err(error) => vec![Effect::Toast(error)],
                        }
                    }
                    EntryPayload::QueryResult { action } => self.execute(&action, query, now),
                }
            }
            ActionCommand::RunCommand(command_id) => self.run_command(command_id, query, now),
            ActionCommand::OpenApplication(path) => match platform::open_path(path) {
                Ok(()) => vec![Effect::ClosePalette],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::RevealPath(path) => match platform::reveal_path(path) {
                Ok(()) => vec![Effect::Toast("Opened in File Explorer".to_string())],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::OpenUrl(url) => match platform::open_url(url) {
                Ok(()) => vec![Effect::ClosePalette],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::WebSearch(query) => {
                match platform::open_url(&web_search::search_url(query)) {
                    Ok(()) => vec![Effect::ClosePalette],
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::CopyText(text) => match platform::copy_to_clipboard(text) {
                Ok(()) => vec![Effect::Toast("Copied to clipboard".to_string())],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::SystemAction(kind) => match platform::run_system_action(*kind) {
                Ok(()) => vec![Effect::ClosePalette],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::SetAlias { .. } | ActionCommand::SetHotkey { .. } => Vec::new(),
            ActionCommand::ClearAlias { preference_key } => {
                self.settings.aliases.remove(preference_key);
                self.save();
                vec![Effect::Toast("Alias removed".to_string())]
            }
            ActionCommand::ClearHotkey { preference_key } => {
                self.settings.entry_hotkeys.remove(preference_key);
                self.save();
                vec![
                    Effect::RefreshHotkeys,
                    Effect::Toast("Hotkey removed".to_string()),
                ]
            }
            ActionCommand::ToggleFavorite { preference_key } => {
                self.settings.toggle_favorite(preference_key);
                let favorite = self.settings.is_favorite(preference_key);
                self.save();
                vec![Effect::Toast(if favorite {
                    "Added to Favorites".to_string()
                } else {
                    "Removed from Favorites".to_string()
                })]
            }
            ActionCommand::ToggleDisabled { preference_key } => {
                self.settings.toggle_disabled(preference_key);
                let disabled = self.settings.disabled_entries.contains(preference_key);
                self.save();
                vec![
                    Effect::RefreshHotkeys,
                    Effect::Toast(if disabled {
                        "Disabled".to_string()
                    } else {
                        "Enabled".to_string()
                    }),
                ]
            }
            ActionCommand::ResetRanking { preference_key } => {
                self.settings.frecency.reset(preference_key);
                self.save();
                vec![Effect::Toast("Ranking reset".to_string())]
            }
            ActionCommand::OpenSettings(tab) => {
                vec![Effect::OpenView(CommandView::Settings(*tab))]
            }
            ActionCommand::RefreshApplications => {
                for feature in &mut self.features {
                    feature.refresh();
                }
                vec![
                    Effect::RefreshEntries,
                    Effect::Toast("Applications refreshed".to_string()),
                ]
            }
            ActionCommand::ClosePalette => vec![Effect::ClosePalette],
            ActionCommand::PopToRoot => Vec::new(),
            ActionCommand::Quit => vec![Effect::Quit],
        }
    }

    fn run_command(&mut self, command_id: &str, query: &str, now: f64) -> Vec<Effect> {
        let Some(command) = self.command_by_id(command_id) else {
            return vec![Effect::Toast("Command is no longer available".to_string())];
        };
        if let Some(view) = command.view {
            return vec![Effect::OpenView(view)];
        }
        if let Some(action) = command.action {
            return self.execute(&action, query, now);
        }
        Vec::new()
    }

    fn record_open(&mut self, entry: &Entry, query: &str, now: f64) {
        if entry.is_query_driven() {
            return;
        }
        self.settings
            .frecency
            .record(&entry.preference_key, query, now);
        self.save();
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
        let bindings = self.settings.bindings();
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
