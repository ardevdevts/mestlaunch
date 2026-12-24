use crate::core::{
    ActionCommand, Command, CommandView, Feature, FeatureContext, Icon, SettingsTab,
};

pub struct SettingsFeature;

impl Feature for SettingsFeature {
    fn id(&self) -> &'static str {
        "settings"
    }

    fn commands(&self) -> Vec<Command> {
        vec![
            Command::new("settings", "Settings", Icon::Settings)
                .subtitle("Configure Mestlauch")
                .keywords(&["preferences", "config", "options"])
                .view(CommandView::Settings(SettingsTab::General)),
            Command::new("applications", "Applications", Icon::App)
                .subtitle("Manage applications")
                .keywords(&["apps", "manage", "installed"])
                .view(CommandView::Settings(SettingsTab::Applications)),
            Command::new("clipboard-settings", "Clipboard Settings", Icon::Clipboard)
                .subtitle("Configure clipboard history")
                .keywords(&["clipboard", "history", "settings", "privacy"])
                .view(CommandView::Settings(SettingsTab::Clipboard)),
            Command::new("about", "About Mestlauch", Icon::Info)
                .subtitle("Version and information")
                .keywords(&["version", "info"])
                .view(CommandView::Settings(SettingsTab::About)),
            Command::new("refresh-applications", "Refresh Applications", Icon::Folder)
                .subtitle("Rescan installed applications")
                .keywords(&["rescan", "reload", "apps"])
                .action(ActionCommand::RefreshApplications),
            Command::new("quit", "Quit Mestlauch", Icon::Power)
                .subtitle("Exit the launcher")
                .keywords(&["exit", "close"])
                .action(ActionCommand::Quit),
        ]
    }

    fn view(&self, command_id: &str) -> Option<CommandView> {
        match command_id {
            "settings" => Some(CommandView::Settings(SettingsTab::General)),
            "applications" => Some(CommandView::Settings(SettingsTab::Applications)),
            "clipboard-settings" => Some(CommandView::Settings(SettingsTab::Clipboard)),
            "about" => Some(CommandView::Settings(SettingsTab::About)),
            _ => None,
        }
    }

    fn actions(&self, _entry: &crate::core::Entry, _ctx: &FeatureContext) -> Vec<crate::core::ActionSpec> {
        Vec::new()
    }
}
