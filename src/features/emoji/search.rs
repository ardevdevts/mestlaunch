use crate::core::fuzzy::{MatchTier, match_query, normalize};
use crate::features::emoji::{ALL_EMOJIS, EmojiCategory, EmojiDef};

fn tier_weight(tier: MatchTier) -> i64 {
    match tier {
        MatchTier::Exact => 5000,
        MatchTier::Prefix => 4000,
        MatchTier::WordStart => 3000,
        MatchTier::Substring => 2000,
        MatchTier::Subsequence => 1000,
    }
}

fn candidate_score(query: &str, candidate: &str, field_rank: i64) -> Option<i64> {
    let matched = match_query(query, candidate)?;
    Some(tier_weight(matched.tier) + field_rank * 100 + matched.shape())
}

fn match_def(
    def: &EmojiDef,
    raw: &str,
    shortcode_query: &str,
    normalized: &str,
) -> Option<i64> {
    if !shortcode_query.is_empty() && def.shortcode.eq_ignore_ascii_case(shortcode_query) {
        return Some(30_000);
    }
    if normalized.is_empty() {
        // Punctuation-only queries such as ":)" match emoticon tags verbatim.
        if raw.is_empty() {
            return None;
        }
        return def
            .keywords
            .split_whitespace()
            .any(|tag| tag.eq_ignore_ascii_case(raw))
            .then_some(8000);
    }
    let mut best: Option<i64> = None;
    let mut consider = |score: Option<i64>| {
        if let Some(score) = score {
            best = Some(best.map_or(score, |current| current.max(score)));
        }
    };
    consider(candidate_score(normalized, def.name, 40));
    consider(candidate_score(normalized, def.shortcode, 35));
    consider(candidate_score(normalized, def.keywords, 5));
    for tag in def.keywords.split_whitespace() {
        consider(candidate_score(normalized, tag, 15));
    }
    best
}

fn query_parts(query: &str) -> (String, String, String) {
    let trimmed = query.trim();
    if trimmed.is_empty() || trimmed == ":" {
        return (String::new(), String::new(), String::new());
    }
    let stripped = trimmed.strip_prefix(':').unwrap_or(trimmed);
    let stripped = stripped.strip_suffix(':').unwrap_or(stripped);
    let shortcode = stripped.trim().to_string();
    let normalized = normalize(&shortcode);
    (trimmed.to_string(), shortcode, normalized)
}

pub fn score_emoji_query(def: &EmojiDef, query: &str) -> Option<i64> {
    let trimmed = query.trim();
    if trimmed.is_empty() || trimmed == ":" {
        return Some(0);
    }
    let (raw, shortcode, normalized) = query_parts(query);
    match_def(def, &raw, &shortcode, &normalized)
}

pub fn emoji_matches(def: &EmojiDef, query: &str) -> bool {
    score_emoji_query(def, query).is_some()
}

/// Returns catalog indices matching the query, ordered by relevance (or catalog
/// order when the query is empty), optionally restricted to one category.
pub fn search_catalog(query: &str, category: Option<EmojiCategory>) -> Vec<usize> {
    let trimmed = query.trim();
    if trimmed.is_empty() || trimmed == ":" {
        return ALL_EMOJIS
            .iter()
            .enumerate()
            .filter(|(_, def)| category.is_none_or(|c| def.category == c))
            .map(|(index, _)| index)
            .collect();
    }
    let (raw, shortcode, normalized) = query_parts(query);
    let mut scored: Vec<(i64, usize)> = Vec::new();
    for (index, def) in ALL_EMOJIS.iter().enumerate() {
        if category.is_some_and(|c| def.category != c) {
            continue;
        }
        if let Some(score) = match_def(def, &raw, &shortcode, &normalized) {
            scored.push((score, index));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, index)| index).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::emoji::{ALL_EMOJIS, find_emoji_by_shortcode};

    #[test]
    fn finds_common_emoji_by_name_keyword_and_shortcode() {
        let joy = search_catalog("tears of joy", None);
        assert!(joy.contains(&find_emoji_by_shortcode("joy").unwrap().0));
        let wave = search_catalog(":wave:", None);
        assert_eq!(ALL_EMOJIS[wave[0]].shortcode, "wave");
        let thumbs = search_catalog("thumbs up", None);
        assert_eq!(ALL_EMOJIS[thumbs[0]].emoji, "👍");
    }

    #[test]
    fn exact_shortcodes_distinguish_plus_and_minus_one() {
        let down = search_catalog(":-1:", None);
        assert_eq!(ALL_EMOJIS[down[0]].shortcode, "-1");
        assert_eq!(ALL_EMOJIS[down[0]].emoji, "👎");
        let up = search_catalog(":+1:", None);
        assert_eq!(ALL_EMOJIS[up[0]].shortcode, "+1");
        assert_eq!(ALL_EMOJIS[up[0]].emoji, "👍");
        let down_plain = search_catalog("-1", None);
        assert_eq!(ALL_EMOJIS[down_plain[0]].shortcode, "-1");
    }

    #[test]
    fn category_filter_limits_results() {
        let flags = search_catalog("", Some(EmojiCategory::Flags));
        assert!(!flags.is_empty());
        assert!(
            flags
                .iter()
                .all(|index| ALL_EMOJIS[*index].category == EmojiCategory::Flags)
        );
        assert!(search_catalog("grinning face", Some(EmojiCategory::Flags)).is_empty());
    }

    #[test]
    fn bare_colon_lists_the_whole_catalog() {
        assert_eq!(search_catalog(":", None).len(), ALL_EMOJIS.len());
        assert_eq!(search_catalog("", None).len(), ALL_EMOJIS.len());
    }

    #[test]
    fn emoticon_query_matches_verbatim_tags() {
        let results = search_catalog(":D", None);
        assert!(!results.is_empty());
        assert!(results.iter().any(|index| {
            ALL_EMOJIS[*index]
                .keywords
                .split_whitespace()
                .any(|tag| tag == ":D")
        }));
    }
}
