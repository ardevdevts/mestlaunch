use crate::core::{Command, CommandView, Feature, Icon};

pub mod data;
pub mod history;
pub mod search;

pub use history::EmojiHistory;
pub use search::{emoji_matches, search_catalog};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EmojiCategory {
    Smileys,
    People,
    Animals,
    Food,
    Travel,
    Activities,
    Objects,
    Symbols,
    Flags,
}

impl EmojiCategory {
    pub const ALL: [EmojiCategory; 9] = [
        EmojiCategory::Smileys,
        EmojiCategory::People,
        EmojiCategory::Animals,
        EmojiCategory::Food,
        EmojiCategory::Travel,
        EmojiCategory::Activities,
        EmojiCategory::Objects,
        EmojiCategory::Symbols,
        EmojiCategory::Flags,
    ];

    pub fn title(self) -> &'static str {
        match self {
            EmojiCategory::Smileys => "Smileys & Emotion",
            EmojiCategory::People => "People & Body",
            EmojiCategory::Animals => "Animals & Nature",
            EmojiCategory::Food => "Food & Drink",
            EmojiCategory::Travel => "Travel & Places",
            EmojiCategory::Activities => "Activities",
            EmojiCategory::Objects => "Objects",
            EmojiCategory::Symbols => "Symbols",
            EmojiCategory::Flags => "Flags",
        }
    }
}

/// The category filter shown in the Emoji Picker header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EmojiFilter {
    #[default]
    All,
    Recent,
    Category(EmojiCategory),
}

impl EmojiFilter {
    pub const ALL: [EmojiFilter; 11] = [
        EmojiFilter::All,
        EmojiFilter::Recent,
        EmojiFilter::Category(EmojiCategory::Smileys),
        EmojiFilter::Category(EmojiCategory::People),
        EmojiFilter::Category(EmojiCategory::Animals),
        EmojiFilter::Category(EmojiCategory::Food),
        EmojiFilter::Category(EmojiCategory::Travel),
        EmojiFilter::Category(EmojiCategory::Activities),
        EmojiFilter::Category(EmojiCategory::Objects),
        EmojiFilter::Category(EmojiCategory::Symbols),
        EmojiFilter::Category(EmojiCategory::Flags),
    ];

    pub fn title(self) -> &'static str {
        match self {
            EmojiFilter::All => "All Categories",
            EmojiFilter::Recent => "Recently Used",
            EmojiFilter::Category(category) => category.title(),
        }
    }
}

pub const EMOJI_CATEGORIES: [EmojiCategory; 9] = EmojiCategory::ALL;

#[derive(Clone, Copy, Debug)]
pub struct EmojiDef {
    pub emoji: &'static str,
    pub name: &'static str,
    pub shortcode: &'static str,
    /// Space-separated search tags and alternate shortcodes.
    pub keywords: &'static str,
    pub category: EmojiCategory,
    /// The five skin-tone glyphs, or empty when the emoji has no skin tones.
    pub tones: &'static [&'static str],
}

#[allow(non_snake_case)]
const fn E(
    emoji: &'static str,
    name: &'static str,
    shortcode: &'static str,
    keywords: &'static str,
    category: EmojiCategory,
    tones: &'static [&'static str],
) -> EmojiDef {
    EmojiDef {
        emoji,
        name,
        shortcode,
        keywords,
        category,
        tones,
    }
}

impl EmojiDef {
    pub fn supports_tone(&self) -> bool {
        !self.tones.is_empty()
    }

    /// The glyph with the chosen skin tone applied. Emojis without skin-tone
    /// support, and the Default tone, always return the base glyph.
    pub fn glyph(&self, tone: crate::core::settings::EmojiSkinTone) -> &'static str {
        match tone.index() {
            Some(index) if self.tones.len() == 5 => self.tones[index],
            _ => self.emoji,
        }
    }
}

pub static ALL_EMOJIS: &[EmojiDef] = data::EMOJIS;

pub fn find_emoji_by_shortcode(shortcode: &str) -> Option<(usize, &'static EmojiDef)> {
    ALL_EMOJIS
        .iter()
        .enumerate()
        .find(|(_, emoji)| emoji.shortcode == shortcode)
}

pub struct EmojiFeature;

impl Feature for EmojiFeature {
    fn commands(&self) -> Vec<Command> {
        vec![
            Command::new("emoji-picker", "Emoji Picker", Icon::Smiley)
                .subtitle("Search, copy, and paste emoji")
                .keywords(&[
                    "emoji",
                    "emojis",
                    "smiley",
                    "smileys",
                    "emoticon",
                    "emoticons",
                    "symbols",
                    "unicode",
                    "reaction",
                ])
                .default_hotkey(
                    crate::core::hotkey::Hotkey::parse("ctrl+alt+e")
                        .expect("default emoji hotkey is valid"),
                )
                .view(CommandView::Emoji),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::settings::EmojiSkinTone;

    #[test]
    fn feature_contributes_the_emoji_picker_command() {
        let commands = EmojiFeature.commands();
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].id, "emoji-picker");
        assert_eq!(commands[0].view, Some(CommandView::Emoji));
        assert_eq!(
            commands[0].default_hotkey,
            crate::core::hotkey::Hotkey::parse("ctrl+alt+e")
        );
    }

    #[test]
    fn skin_tones_apply_only_to_tone_capable_emoji() {
        let (_, wave) = find_emoji_by_shortcode("wave").expect("waving hand");
        assert!(wave.supports_tone());
        assert_eq!(wave.glyph(EmojiSkinTone::Default), "👋");
        assert_eq!(wave.glyph(EmojiSkinTone::Light), "👋🏻");
        assert_eq!(wave.glyph(EmojiSkinTone::Medium), "👋🏽");
        assert_eq!(wave.glyph(EmojiSkinTone::Dark), "👋🏿");

        let (_, joy) = find_emoji_by_shortcode("joy").expect("joy");
        assert!(!joy.supports_tone());
        for tone in EmojiSkinTone::ALL {
            assert_eq!(joy.glyph(tone), joy.emoji);
        }
    }

    #[test]
    fn holding_hands_keeps_the_interior_handshake_unmodified() {
        let (_, hands) =
            find_emoji_by_shortcode("people_holding_hands").expect("people holding hands");
        assert_eq!(hands.glyph(EmojiSkinTone::Light), "🧑🏻‍🤝‍🧑🏻");
        assert_eq!(hands.glyph(EmojiSkinTone::Medium), "🧑🏽‍🤝‍🧑🏽");
        assert_eq!(hands.glyph(EmojiSkinTone::Dark), "🧑🏿‍🤝‍🧑🏿");
        for tone in [
            EmojiSkinTone::Light,
            EmojiSkinTone::MediumLight,
            EmojiSkinTone::Medium,
            EmojiSkinTone::MediumDark,
            EmojiSkinTone::Dark,
        ] {
            let glyph = hands.glyph(tone);
            assert!(glyph.contains("🤝‍"), "handshake must be followed by ZWJ: {glyph}");
            assert!(!glyph.contains("🤝🏻"));
            assert!(!glyph.contains("🤝🏼"));
            assert!(!glyph.contains("🤝🏽"));
            assert!(!glyph.contains("🤝🏾"));
            assert!(!glyph.contains("🤝🏿"));
        }
        let (_, family) = find_emoji_by_shortcode("family").expect("family");
        assert!(!family.supports_tone(), "family has no Unicode tone variants");
    }

    #[test]
    fn tone_variants_are_complete_and_distinct() {
        for emoji in ALL_EMOJIS {
            if emoji.supports_tone() {
                assert_eq!(emoji.tones.len(), 5);
                assert_eq!(emoji.glyph(EmojiSkinTone::Default), emoji.emoji);
                let mut seen = std::collections::HashSet::new();
                for tone in EmojiSkinTone::ALL {
                    let glyph = emoji.glyph(tone);
                    if tone != EmojiSkinTone::Default {
                        assert_ne!(glyph, emoji.emoji, "{} should change with tone", emoji.name);
                    }
                    assert!(
                        seen.insert(glyph),
                        "duplicate tone glyph for {}",
                        emoji.name
                    );
                }
            }
        }
    }
}
