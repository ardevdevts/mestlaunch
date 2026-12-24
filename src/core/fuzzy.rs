#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchTier {
    Exact,
    Prefix,
    WordStart,
    Substring,
    Subsequence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FuzzyMatch {
    pub tier: MatchTier,
    pub offset: usize,
    pub query_len: usize,
    pub candidate_len: usize,
    pub spread: usize,
}

impl FuzzyMatch {
    pub fn shape(&self) -> i64 {
        let offset_penalty = (self.offset as i64 * 4).min(40);
        let length_penalty = self.candidate_len.saturating_sub(self.query_len).min(40) as i64;
        let spread_penalty = (self.spread as i64).min(19);
        (99 - offset_penalty - length_penalty - spread_penalty).clamp(0, 99)
    }
}

pub fn normalize(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut pending_space = false;
    for ch in input.chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            out.push(ch);
        } else {
            pending_space = true;
        }
    }
    out
}

pub fn normalize_alias(input: &str) -> String {
    input
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn match_query(query: &str, candidate: &str) -> Option<FuzzyMatch> {
    let q = normalize(query);
    let c = normalize(candidate);
    if q.is_empty() {
        return Some(FuzzyMatch {
            tier: MatchTier::Exact,
            offset: 0,
            query_len: 0,
            candidate_len: c.chars().count(),
            spread: 0,
        });
    }
    if c.is_empty() {
        return None;
    }

    let candidate_len = c.chars().count();
    let query_len = q.chars().count();

    if c == q {
        return Some(FuzzyMatch {
            tier: MatchTier::Exact,
            offset: 0,
            query_len,
            candidate_len,
            spread: 0,
        });
    }

    if c.starts_with(&q) {
        return Some(FuzzyMatch {
            tier: MatchTier::Prefix,
            offset: 0,
            query_len,
            candidate_len,
            spread: 0,
        });
    }

    if let Some(offset) = word_start_offset(&c, &q) {
        return Some(FuzzyMatch {
            tier: MatchTier::WordStart,
            offset,
            query_len,
            candidate_len,
            spread: 0,
        });
    }

    if let Some(offset) = c.find(&q) {
        return Some(FuzzyMatch {
            tier: MatchTier::Substring,
            offset: c[..offset].chars().count(),
            query_len,
            candidate_len,
            spread: 0,
        });
    }

    subsequence_match(&q, &c).map(|(offset, spread)| FuzzyMatch {
        tier: MatchTier::Subsequence,
        offset,
        query_len,
        candidate_len,
        spread,
    })
}

fn word_start_offset(candidate: &str, query: &str) -> Option<usize> {
    let mut char_offset = 0usize;
    let mut at_word_start = true;
    for (byte_offset, ch) in candidate.char_indices() {
        if at_word_start && candidate[byte_offset..].starts_with(query) {
            return Some(char_offset);
        }
        at_word_start = ch == ' ';
        char_offset += 1;
    }
    None
}

fn subsequence_match(query: &str, candidate: &str) -> Option<(usize, usize)> {
    let mut query_chars = query.chars().peekable();
    let mut first_match: Option<usize> = None;
    let mut last_match: Option<usize> = None;
    let mut matched = 0usize;
    let mut spread = 0usize;

    for (index, ch) in candidate.chars().enumerate() {
        let Some(&wanted) = query_chars.peek() else {
            break;
        };
        if ch == wanted {
            query_chars.next();
            if first_match.is_none() {
                first_match = Some(index);
            }
            if let Some(last) = last_match {
                spread += index.saturating_sub(last + 1);
            }
            last_match = Some(index);
            matched += 1;
        }
    }

    if matched == query.chars().count() {
        first_match.map(|offset| (offset, spread))
    } else {
        None
    }
}

pub fn alias_match(alias: &str, query: &str) -> Option<(i64, i64)> {
    let alias = normalize_alias(alias);
    let query = normalize_alias(query);
    if alias.is_empty() || query.is_empty() {
        return None;
    }
    if alias == query {
        return Some((10_000, 99));
    }
    if alias.starts_with(&query) {
        let shape = (99 - (alias.chars().count().saturating_sub(query.chars().count()) as i64 * 4)).clamp(0, 99);
        return Some((6_000, shape));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_are_ordered() {
        assert_eq!(match_query("code", "Code").unwrap().tier, MatchTier::Exact);
        assert_eq!(match_query("vis", "Visual Studio Code").unwrap().tier, MatchTier::Prefix);
        assert_eq!(match_query("studio", "Visual Studio Code").unwrap().tier, MatchTier::WordStart);
        assert_eq!(match_query("tudio", "Visual Studio Code").unwrap().tier, MatchTier::Substring);
        assert_eq!(match_query("vsc", "Visual Studio Code").unwrap().tier, MatchTier::Subsequence);
        assert!(match_query("zzz", "Visual Studio Code").is_none());
    }

    #[test]
    fn normalization_folds_separators() {
        assert_eq!(normalize("Visual_Studio-Code.exe"), "visual studio code exe");
        assert_eq!(normalize_alias("  Go   Compose "), "go compose");
    }

    #[test]
    fn alias_matching_is_strict_prefix() {
        assert_eq!(alias_match("gc", "gc"), Some((10_000, 99)));
        assert_eq!(alias_match("gc", "g").unwrap().0, 6_000);
        assert!(alias_match("gc", "gcx").is_none());
        assert!(alias_match("gc", "g c").is_none());
    }
}
