use crate::core::clipboard::{ClipboardItem, ClipboardKind};
use crate::core::settings::ClipboardPrimaryAction;
use crate::core::{ActionCommand, ActionSpec, Icon};

use super::AppCore;

impl AppCore {
    pub fn clipboard_actions_for(&self, item: &ClipboardItem) -> Vec<ActionSpec> {
        let id = item.id.clone();
        let primary_is_copy =
            self.settings.clipboard_primary_action == ClipboardPrimaryAction::Copy;
        let mut actions = Vec::new();
        if primary_is_copy {
            actions.push(
                ActionSpec::new(
                    "Copy to Clipboard",
                    ActionCommand::ClipboardCopy(id.clone()),
                )
                .shortcut("Enter")
                .icon(Icon::Copy)
                .primary(),
            );
            actions.push(
                ActionSpec::new(
                    "Paste to Active App",
                    ActionCommand::ClipboardPaste(id.clone()),
                )
                .shortcut("Ctrl+Enter")
                .icon(Icon::ClipboardPaste),
            );
        } else {
            actions.push(
                ActionSpec::new(
                    "Paste to Active App",
                    ActionCommand::ClipboardPaste(id.clone()),
                )
                .shortcut("Enter")
                .icon(Icon::ClipboardPaste)
                .primary(),
            );
            actions.push(
                ActionSpec::new(
                    "Copy to Clipboard",
                    ActionCommand::ClipboardCopy(id.clone()),
                )
                .shortcut("Ctrl+Enter")
                .icon(Icon::Copy),
            );
        }
        if item.kind.is_textual() {
            actions.push(
                ActionSpec::new(
                    "Paste as Plain Text",
                    ActionCommand::ClipboardPastePlain(id.clone()),
                )
                .icon(Icon::Type),
            );
        }
        if item.kind == ClipboardKind::Link {
            if let Some(url) = &item.text {
                actions.push(
                    ActionSpec::new("Open Link", ActionCommand::ClipboardOpenLink(url.clone()))
                        .icon(Icon::ExternalLink),
                );
            }
        }
        if item.kind == ClipboardKind::Email {
            if let Some(email) = &item.text {
                actions.push(
                    ActionSpec::new(
                        "Compose Email",
                        ActionCommand::ClipboardOpenLink(format!("mailto:{email}")),
                    )
                    .icon(Icon::Mail),
                );
            }
        }
        if item.kind == ClipboardKind::Files {
            if let Some(first) = item.files.first() {
                actions.push(
                    ActionSpec::new(
                        format!("Show in {}", crate::platform::file_manager_name()),
                        ActionCommand::ClipboardRevealFile(first.clone()),
                    )
                    .icon(Icon::FolderOpen),
                );
            }
        }
        actions.push(
            ActionSpec::new(
                "Save to File",
                ActionCommand::ClipboardSaveToFile(id.clone()),
            )
            .icon(Icon::Save),
        );
        actions.push(
            ActionSpec::new(
                "Rename Entry",
                ActionCommand::ClipboardRename {
                    id: id.clone(),
                    name: String::new(),
                },
            )
            .shortcut("Ctrl+E")
            .icon(Icon::Pencil),
        );
        actions.push(
            ActionSpec::new(
                if item.pinned {
                    "Unpin Entry"
                } else {
                    "Pin Entry"
                },
                ActionCommand::ClipboardTogglePin(id.clone()),
            )
            .shortcut("Ctrl+.")
            .icon(if item.pinned { Icon::PinOff } else { Icon::Pin }),
        );
        actions.push(
            ActionSpec::new("Delete Entry", ActionCommand::ClipboardDelete(id.clone()))
                .shortcut("Ctrl+X")
                .icon(Icon::Trash)
                .dangerous(),
        );
        let mut delete_children = Vec::new();
        for (label, minutes) in [
            ("Last 5 Minutes", 5u32),
            ("Last 15 Minutes", 15),
            ("Last 30 Minutes", 30),
            ("Last Hour", 60),
            ("Last 24 Hours", 1440),
        ] {
            delete_children.push(
                ActionSpec::new(label, ActionCommand::ClipboardDeleteOlder { minutes })
                    .icon(Icon::Trash)
                    .dangerous(),
            );
        }
        actions.push(
            ActionSpec::new("Delete Entries…", ActionCommand::PopToRoot)
                .icon(Icon::Eraser)
                .dangerous()
                .children(delete_children),
        );
        actions.push(
            ActionSpec::new("Delete All Entries", ActionCommand::ClipboardClearAll)
                .shortcut("Ctrl+Shift+X")
                .icon(Icon::Eraser)
                .dangerous(),
        );
        actions
    }
}
