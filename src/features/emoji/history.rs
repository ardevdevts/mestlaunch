use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentEmoji {
    pub shortcode: String,
    pub glyph: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EmojiHistory {
    #[serde(default)]
    pub entries: Vec<RecentEmoji>,
}

impl EmojiHistory {
    pub const MAX_ENTRIES: usize = 32;

    pub fn record(&mut self, shortcode: &str, glyph: &str) {
        let shortcode = shortcode.trim();
        let glyph = glyph.trim();
        if shortcode.is_empty() || glyph.is_empty() {
            return;
        }
        self.entries.retain(|entry| entry.shortcode != shortcode);
        self.entries.insert(
            0,
            RecentEmoji {
                shortcode: shortcode.to_string(),
                glyph: glyph.to_string(),
            },
        );
        self.entries.truncate(Self::MAX_ENTRIES);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_newest_first_and_dedupes() {
        let mut history = EmojiHistory::default();
        history.record("wave", "👋");
        history.record("joy", "😂");
        history.record("wave", "👋🏽");
        assert_eq!(history.entries.len(), 2);
        assert_eq!(history.entries[0].shortcode, "wave");
        assert_eq!(history.entries[0].glyph, "👋🏽");
        assert_eq!(history.entries[1].shortcode, "joy");
    }

    #[test]
    fn trims_to_limit() {
        let mut history = EmojiHistory::default();
        for index in 0..(EmojiHistory::MAX_ENTRIES + 5) {
            history.record(&format!("code{index}"), "😀");
        }
        assert_eq!(history.entries.len(), EmojiHistory::MAX_ENTRIES);
        assert_eq!(
            history.entries[0].shortcode,
            format!("code{}", EmojiHistory::MAX_ENTRIES + 4)
        );
    }

    #[test]
    fn ignores_empty_values_and_clears() {
        let mut history = EmojiHistory::default();
        history.record("", "👋");
        history.record("wave", "");
        assert!(history.is_empty());
        history.record("wave", "👋");
        history.clear();
        assert!(history.is_empty());
    }
}
