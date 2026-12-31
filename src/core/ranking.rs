use std::cmp::Ordering;

use crate::core::frecency::Usage;
use crate::core::fuzzy::{MatchTier, alias_match, match_query, normalize};
use crate::core::settings::Settings;
use crate::core::{Entry, EntryKind};

#[cfg(test)]
pub const CELL_ALIAS_EXACT: i64 = 10_000;
pub const CELL_RECENT_TERM: i64 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchAliasRole {
    Name,
    Owner,
}

#[derive(Clone, Debug)]
pub struct SearchAlias {
    pub text: String,
    pub role: SearchAliasRole,
}

#[derive(Clone, Debug, Default)]
pub struct SearchProfile {
    pub aliases: Vec<SearchAlias>,
}

impl SearchProfile {
    pub fn build(
        alternate_titles: &[String],
        subtitle: Option<&str>,
        keywords: &[String],
        owner_name: Option<&str>,
    ) -> Self {
        let mut aliases = Vec::new();
        for title in alternate_titles {
            let text = normalize(title);
            if !text.is_empty() {
                aliases.push(SearchAlias {
                    text,
                    role: SearchAliasRole::Name,
                });
            }
        }
        for keyword in keywords {
            let text = normalize(keyword);
            if !text.is_empty() {
                aliases.push(SearchAlias {
                    text,
                    role: SearchAliasRole::Owner,
                });
            }
        }
        if let Some(subtitle) = subtitle {
            let text = normalize(subtitle);
            if !text.is_empty() {
                aliases.push(SearchAlias {
                    text,
                    role: SearchAliasRole::Owner,
                });
            }
        }
        if let Some(owner) = owner_name {
            let text = normalize(owner);
            if !text.is_empty() {
                aliases.push(SearchAlias {
                    text,
                    role: SearchAliasRole::Owner,
                });
            }
        }
        Self { aliases }
    }
}

pub fn cell_for(role: SearchAliasRole, tier: MatchTier) -> i64 {
    match (role, tier) {
        (SearchAliasRole::Name, MatchTier::Exact) => 6_500,
        (SearchAliasRole::Name, MatchTier::Prefix) => 3_000,
        (SearchAliasRole::Owner, MatchTier::Exact) => 2_500,
        (SearchAliasRole::Name, MatchTier::WordStart) => 2_400,
        (SearchAliasRole::Owner, MatchTier::Prefix) => 2_000,
        (SearchAliasRole::Name, MatchTier::Substring) => 1_800,
        (SearchAliasRole::Owner, MatchTier::WordStart) => 1_500,
        (SearchAliasRole::Owner, MatchTier::Substring) => 1_100,
        (SearchAliasRole::Name, MatchTier::Subsequence) => 1_000,
        (SearchAliasRole::Owner, MatchTier::Subsequence) => 800,
    }
}

#[derive(Clone, Debug)]
pub struct RankedEntry {
    pub entry: Entry,
    pub cell: i64,
    pub shape: i64,
    pub frecency: f64,
}

#[derive(Clone, Debug)]
pub struct Section {
    pub kind: EntryKind,
    pub title: &'static str,
    pub entries: Vec<RankedEntry>,
}

pub fn rank_entries(
    entries: &[Entry],
    query: &str,
    settings: &Settings,
    now: f64,
) -> Vec<RankedEntry> {
    let query = query.trim();
    let folded_query = normalize(query);
    let mut ranked = Vec::new();

    for entry in entries {
        if settings.is_entry_disabled(entry) {
            continue;
        }
        let usage = settings.frecency.usage(&entry.preference_key, now);
        let favorite = settings
            .favorites
            .iter()
            .any(|key| key == &entry.preference_key);

        if query.is_empty() {
            ranked.push(RankedEntry {
                entry: entry.clone(),
                cell: if favorite { 1 } else { 0 },
                shape: 0,
                frecency: usage.frecency,
            });
            continue;
        }

        if entry.is_query_driven() {
            ranked.push(RankedEntry {
                entry: entry.clone(),
                cell: 0,
                shape: 0,
                frecency: 0.0,
            });
            continue;
        }

        let alias = settings.aliases.get(&entry.preference_key);
        let Some((cell, shape)) = best_match(entry, &folded_query, alias, &usage) else {
            continue;
        };

        ranked.push(RankedEntry {
            entry: entry.clone(),
            cell,
            shape,
            frecency: usage.frecency,
        });
    }

    ranked.sort_by(|a, b| {
        let priority_a = a.entry.kind.descriptor().rank_priority;
        let priority_b = b.entry.kind.descriptor().rank_priority;
        priority_a
            .cmp(&priority_b)
            .then_with(|| b.cell.cmp(&a.cell))
            .then_with(|| b.shape.cmp(&a.shape))
            .then_with(|| {
                b.frecency
                    .partial_cmp(&a.frecency)
                    .unwrap_or(Ordering::Equal)
            })
            .then_with(|| {
                // File rows are query-driven and arrive ordered by the file
                // index's in-memory search. Keep that relevance order inside
                // the Files section instead of re-sorting by name.
                if a.entry.kind == EntryKind::File && b.entry.kind == EntryKind::File {
                    return Ordering::Equal;
                }
                a.entry
                    .name
                    .to_lowercase()
                    .cmp(&b.entry.name.to_lowercase())
            })
    });

    ranked
}

fn best_match(
    entry: &Entry,
    query: &str,
    alias: Option<&String>,
    usage: &Usage,
) -> Option<(i64, i64)> {
    let mut best: Option<(i64, i64)> = None;
    let mut consider = |cell: i64, shape: i64| {
        if best
            .map(|(best_cell, best_shape)| (cell, shape) > (best_cell, best_shape))
            .unwrap_or(true)
        {
            best = Some((cell, shape));
        }
    };

    if let Some(alias) = alias {
        if let Some((cell, shape)) = alias_match(alias, query) {
            consider(cell, shape);
        }
    }

    if let Some(matched) = match_query(query, &entry.name) {
        consider(
            cell_for(SearchAliasRole::Name, matched.tier),
            matched.shape(),
        );
    }

    for title in &entry.alternate_titles {
        if let Some(matched) = match_query(query, title) {
            consider(
                cell_for(SearchAliasRole::Name, matched.tier),
                matched.shape(),
            );
        }
    }

    for alias in &entry.search.aliases {
        if let Some(matched) = match_query(query, &alias.text) {
            consider(cell_for(alias.role, matched.tier), matched.shape());
        }
    }

    for term in &usage.search_terms {
        if term.starts_with(query) || query.starts_with(term) {
            consider(CELL_RECENT_TERM, 50);
        }
    }

    best
}

pub fn group_sections(ranked: Vec<RankedEntry>) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    for ranked_entry in ranked {
        let kind = ranked_entry.entry.kind;
        if let Some(section) = sections.last_mut().filter(|section| section.kind == kind) {
            section.entries.push(ranked_entry);
        } else {
            sections.push(Section {
                kind,
                title: kind.descriptor().section_title,
                entries: vec![ranked_entry],
            });
        }
    }
    sections
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Entry, EntryKind, EntryPayload, Icon};

    fn entry(id: &str, name: &str, kind: EntryKind) -> Entry {
        Entry::new(
            id,
            name,
            kind,
            Icon::App,
            EntryPayload::Command {
                command_id: id.into(),
            },
        )
    }

    #[test]
    fn alias_beats_fuzzy_title() {
        let mut settings = Settings::default();
        settings.aliases.insert("app:code".into(), "vs".into());
        let entries = vec![
            entry("app:code", "Visual Studio Code", EntryKind::Application),
            entry("app:vs", "VS", EntryKind::Application),
        ];
        let ranked = rank_entries(&entries, "vs", &settings, 0.0);
        assert_eq!(ranked[0].entry.id, "app:code");
        assert_eq!(ranked[0].cell, CELL_ALIAS_EXACT);
    }

    #[test]
    fn disabled_entries_are_hidden() {
        let mut settings = Settings::default();
        settings.disabled_entries.insert("app:code".into());
        let entries = vec![entry(
            "app:code",
            "Visual Studio Code",
            EntryKind::Application,
        )];
        assert!(rank_entries(&entries, "code", &settings, 0.0).is_empty());
    }

    #[test]
    fn query_driven_entries_are_always_included() {
        let settings = Settings::default();
        let entries = vec![
            entry("app:code", "Visual Studio Code", EntryKind::Application),
            Entry::new(
                "calc:result",
                "134",
                EntryKind::Calculator,
                Icon::Calculator,
                EntryPayload::Calculator {
                    expression: "60 + 74".into(),
                    answer: "134".into(),
                    raw: "134".into(),
                    swap_query: None,
                    can_chain: true,
                },
            ),
            Entry::new(
                "web:search",
                "Search the web for “60 + 74”",
                EntryKind::QueryResult,
                Icon::Globe,
                EntryPayload::QueryResult {
                    action: crate::core::ActionCommand::WebSearch("60 + 74".into()),
                },
            ),
        ];
        let ranked = rank_entries(&entries, "60 + 74", &settings, 0.0);
        assert_eq!(ranked[0].entry.kind, EntryKind::Calculator);
        assert_eq!(ranked[1].entry.kind, EntryKind::QueryResult);
    }

    #[test]
    fn sections_follow_kind_priority() {
        let settings = Settings::default();
        let entries = vec![
            entry("app:code", "Code", EntryKind::Application),
            entry("cmd:settings", "Settings", EntryKind::Command),
        ];
        let ranked = rank_entries(&entries, "", &settings, 0.0);
        let sections = group_sections(ranked);
        assert_eq!(sections[0].kind, EntryKind::Command);
        assert_eq!(sections[1].kind, EntryKind::Application);
    }

    #[test]
    fn file_section_keeps_search_order_below_apps_and_above_web_fallback() {
        let settings = Settings::default();
        let file = |name: &str| {
            Entry::new(
                format!("file:/tmp/{name}"),
                name,
                EntryKind::File,
                Icon::FileText,
                EntryPayload::File {
                    path: format!("/tmp/{name}").into(),
                    is_dir: false,
                },
            )
        };
        let entries = vec![
            Entry::new(
                "web:search",
                "Search the web for “report”",
                EntryKind::QueryResult,
                Icon::Globe,
                EntryPayload::QueryResult {
                    action: crate::core::ActionCommand::WebSearch("report".into()),
                },
            ),
            file("zeta-report.txt"),
            file("report.txt"),
            file("alpha-report.txt"),
            entry("app:reports", "Reports", EntryKind::Application),
            entry("cmd:report", "Report Command", EntryKind::Command),
        ];
        let sections = group_sections(rank_entries(&entries, "report", &settings, 0.0));
        let kinds: Vec<EntryKind> = sections.iter().map(|section| section.kind).collect();
        assert_eq!(
            kinds,
            vec![
                EntryKind::Command,
                EntryKind::Application,
                EntryKind::File,
                EntryKind::QueryResult
            ]
        );
        let file_section = sections
            .iter()
            .find(|section| section.kind == EntryKind::File)
            .expect("Files section");
        let names: Vec<&str> = file_section
            .entries
            .iter()
            .map(|ranked| ranked.entry.name.as_str())
            .collect();
        assert_eq!(names, vec!["zeta-report.txt", "report.txt", "alpha-report.txt"]);
    }
}
