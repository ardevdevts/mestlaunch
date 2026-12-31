use crate::core::{Command, CommandView, Feature, Icon};

pub struct ClipboardFeature;

impl Feature for ClipboardFeature {
    fn commands(&self) -> Vec<Command> {
        vec![
            Command::new("clipboard-history", "Clipboard History", Icon::Clipboard)
                .subtitle("Browse, search, and paste recent clipboard items")
                .keywords(&["clipboard", "history", "paste", "copy", "pinned"])
                .view(CommandView::Clipboard),
        ]
    }
}
