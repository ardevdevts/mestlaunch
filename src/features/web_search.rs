use crate::core::{
    ActionCommand, ActionSpec, Entry, EntryKind, EntryPayload, Feature, FeatureContext, Icon,
};
use crate::features::calculator;

pub struct WebSearchFeature;

impl Feature for WebSearchFeature {
    fn entries(&self, query: &str, ctx: &FeatureContext) -> Vec<Entry> {
        let query = query.trim();
        if query.is_empty() {
            return Vec::new();
        }
        if let Some(url) = detect_url(query) {
            return vec![
                Entry::new(
                    "web:open-url",
                    format!("Open {url}"),
                    EntryKind::QueryResult,
                    Icon::Globe,
                    EntryPayload::QueryResult {
                        action: ActionCommand::OpenUrl(url.clone()),
                    },
                )
                .subtitle("Open URL")
                .keywords(&["url", "open", "browser"]),
            ];
        }
        if calculator::evaluate_with_context(query, ctx).is_some() {
            return Vec::new();
        }
        vec![
            Entry::new(
                "web:search",
                format!("Search the web for “{query}”"),
                EntryKind::QueryResult,
                Icon::Globe,
                EntryPayload::QueryResult {
                    action: ActionCommand::WebSearch(query.to_string()),
                },
            )
            .subtitle("Web Search")
            .keywords(&["web", "search", "google"]),
        ]
    }

    fn actions(&self, entry: &Entry, _ctx: &FeatureContext) -> Vec<ActionSpec> {
        let EntryPayload::QueryResult { action } = &entry.payload else {
            return Vec::new();
        };
        vec![
            ActionSpec::new(entry.kind.descriptor().open_verb, action.clone())
                .shortcut("Enter")
                .icon(Icon::ExternalLink)
                .primary(),
        ]
    }
}

pub fn detect_url(query: &str) -> Option<String> {
    let query = query.trim();
    if query.is_empty() || query.chars().any(char::is_whitespace) {
        return None;
    }
    if query.starts_with("http://") || query.starts_with("https://") {
        return Some(query.to_string());
    }
    if query.contains('.')
        && !query.starts_with('.')
        && !query.ends_with('.')
        && query.chars().any(|ch| ch.is_alphabetic())
    {
        return Some(format!("https://{query}"));
    }
    None
}

pub fn search_url(query: &str) -> String {
    format!("https://www.google.com/search?q={}", encode_query(query))
}

fn encode_query(query: &str) -> String {
    let mut encoded = String::new();
    for byte in query.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(*byte as char);
            }
            b' ' => encoded.push('+'),
            other => encoded.push_str(&format!("%{other:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_urls() {
        assert_eq!(
            detect_url("https://example.com"),
            Some("https://example.com".into())
        );
        assert_eq!(
            detect_url("example.com"),
            Some("https://example.com".into())
        );
        assert_eq!(detect_url("code"), None);
        assert_eq!(detect_url("2.5"), None);
        assert_eq!(detect_url("hello world.com"), None);
    }

    #[test]
    fn encodes_search_queries() {
        assert_eq!(
            search_url("rust rune"),
            "https://www.google.com/search?q=rust+rune"
        );
    }
}
