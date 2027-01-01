use crate::core::settings::EmojiSkinTone;
use crate::core::{ActionCommand, ActionSpec, Icon};
use crate::features::emoji::EmojiDef;
use crate::storage;

use super::AppCore;

impl AppCore {
    pub fn record_emoji_use(&mut self, shortcode: &str, glyph: &str) {
        self.emoji_history.record(shortcode, glyph);
        if let Err(error) = storage::save_emoji_history(&self.emoji_history) {
            eprintln!("mestlauch: failed to save emoji history: {error}");
        }
    }

    pub fn clear_emoji_history(&mut self) {
        self.emoji_history.clear();
        if let Err(error) = storage::save_emoji_history(&self.emoji_history) {
            eprintln!("mestlauch: failed to save emoji history: {error}");
        }
    }

    pub fn emoji_actions_for(&self, def: &EmojiDef, glyph: &str) -> Vec<ActionSpec> {
        let glyph = glyph.to_string();
        let shortcode = def.shortcode.to_string();
        let name = def.name.to_string();
        let mut actions = vec![
            ActionSpec::new(
                "Paste Emoji",
                ActionCommand::EmojiPaste {
                    glyph: glyph.clone(),
                    shortcode: shortcode.clone(),
                },
            )
            .shortcut("Enter")
            .icon(Icon::ClipboardPaste)
            .primary(),
            ActionSpec::new(
                "Copy Emoji",
                ActionCommand::EmojiCopy {
                    glyph: glyph.clone(),
                    shortcode: shortcode.clone(),
                },
            )
            .shortcut("Ctrl+Enter")
            .icon(Icon::Copy),
            ActionSpec::new("Copy Emoji Name", ActionCommand::CopyText(name))
                .icon(Icon::Type),
            ActionSpec::new(
                "Copy Shortcode",
                ActionCommand::CopyText(format!(":{shortcode}:")),
            )
            .icon(Icon::Hash),
        ];
        let mut tone_actions = Vec::new();
        for tone in EmojiSkinTone::ALL {
            let mut action = ActionSpec::new(tone.label(), ActionCommand::EmojiSetSkinTone(tone));
            if self.settings.emoji_skin_tone == tone {
                action = action.icon(Icon::Check);
            }
            tone_actions.push(action);
        }
        actions.push(
            ActionSpec::new("Skin Tone", ActionCommand::PopToRoot)
                .icon(Icon::Smiley)
                .children(tone_actions),
        );
        if !self.emoji_history.is_empty() {
            actions.push(
                ActionSpec::new("Clear Recently Used", ActionCommand::EmojiClearRecent)
                    .icon(Icon::Eraser)
                    .dangerous(),
            );
        }
        actions
    }
}
