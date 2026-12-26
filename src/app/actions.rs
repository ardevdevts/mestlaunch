use crate::core::{
    ActionCommand, ActionSpec, Entry, EntryPayload, FeatureContext, Icon, SystemActionKind,
};

use super::AppCore;

impl AppCore {
    pub fn actions_for(&self, entry: &Entry, now: f64) -> Vec<ActionSpec> {
        let ctx = FeatureContext {
            settings: &self.settings,
            now,
            currency: &self.currency,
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
                EntryPayload::Calculator {
                    expression,
                    answer,
                    raw,
                    ..
                } => (
                    entry.kind.descriptor().open_verb.to_string(),
                    ActionCommand::CalculatorCopy {
                        expression: expression.clone(),
                        answer: answer.clone(),
                        raw: raw.clone(),
                    },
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
}
