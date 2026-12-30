use crate::core::{
    ActionCommand, ActionSpec, Entry, EntryKind, EntryPayload, Feature, FeatureContext,
    SystemActionKind,
};

pub struct SystemActionsFeature;

impl Feature for SystemActionsFeature {
    fn id(&self) -> &'static str {
        "system-actions"
    }

    fn entries(&self, _query: &str, _ctx: &FeatureContext) -> Vec<Entry> {
        SystemActionKind::ALL
            .iter()
            .map(|action| {
                let slug = match action {
                    SystemActionKind::OpenSettings => "open-settings",
                    SystemActionKind::OpenTaskManager => "open-task-manager",
                    SystemActionKind::OpenFileExplorer => "open-file-explorer",
                    SystemActionKind::OpenTerminal => "open-terminal",
                    SystemActionKind::LockScreen => "lock-screen",
                };
                Entry::new(
                    format!("sys:{slug}"),
                    action.title(),
                    EntryKind::SystemAction,
                    action.icon(),
                    EntryPayload::SystemAction { action: *action },
                )
                .subtitle(action.subtitle())
                .preference_key(format!("sys:{slug}"))
                .keywords(&["system", "windows", "linux"])
            })
            .collect()
    }

    fn actions(&self, entry: &Entry, _ctx: &FeatureContext) -> Vec<ActionSpec> {
        let EntryPayload::SystemAction { action } = entry.payload else {
            return Vec::new();
        };
        vec![
            ActionSpec::new(
                "system.run",
                entry.kind.descriptor().open_verb,
                "Actions",
                ActionCommand::SystemAction(action),
            )
            .shortcut("Enter")
            .icon(entry.icon)
            .primary(),
        ]
    }
}
