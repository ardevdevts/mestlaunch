use crate::core::{Command, CommandView, Feature, Icon};

pub struct ClipboardFeature;

impl Feature for ClipboardFeature {
    fn id(&self) -> &'static str {
        "clipboard"
    }

    fn commands(&self) -> Vec<Command> {
        vec![
            Command::new("clipboard-history", "Clipboard History", Icon::Clipboard)
                .subtitle("Browse, search, and paste recent clipboard items")
                .keywords(&["clipboard", "history", "paste", "copy", "pinned"])
                .view(CommandView::Clipboard),
        ]
    }

    fn view(&self, command_id: &str) -> Option<CommandView> {
        match command_id {
            "clipboard-history" => Some(CommandView::Clipboard),
            _ => None,
        }
    }
}
