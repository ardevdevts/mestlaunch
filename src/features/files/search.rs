use crate::core::fuzzy::{MatchTier, normalize};
use crate::core::path::glob_path;
use crate::core::ranking::{SearchAliasRole, cell_for};
use crate::features::files::model::FileRecord;

#[derive(Clone, Copy)]
struct Score {
    name_hit: bool,
    cell: i64,
    shape: i64,
    name_len: usize,
    path_len: usize,
}

/// Pure in-memory search over a file snapshot; never touches the filesystem.
///
/// Reuses Mestlauch's fuzzy tiers, weights name/stem matches above parent path
/// tokens, keeps single-character queries substring-only, and orders ties
/// deterministically by shorter name/path and then normalized path.
pub fn search_records(records: &[FileRecord], query: &str, limit: usize) -> Vec<FileRecord> {
    let query = normalize(query);
    if query.is_empty() || limit == 0 {
        return Vec::new();
    }
    let terms: Vec<&str> = query.split_whitespace().collect();
    let single_char = query.chars().count() == 1;

    let mut scored: Vec<(Score, &FileRecord)> = Vec::new();
    for record in records {
        let name = normalize(&record.name);
        let stem = normalize(&record.stem);
        let parent = normalize(&glob_path(&record.parent));
        let Some(score) = score_record(&query, &terms, single_char, &name, &stem, &parent) else {
            continue;
        };
        scored.push((score, record));
    }

    scored.sort_by(|(a, record_a), (b, record_b)| {
        b.name_hit
            .cmp(&a.name_hit)
            .then_with(|| b.cell.cmp(&a.cell))
            .then_with(|| b.shape.cmp(&a.shape))
            .then_with(|| a.name_len.cmp(&b.name_len))
            .then_with(|| a.path_len.cmp(&b.path_len))
            .then_with(|| record_a.key().cmp(&record_b.key()))
    });
    scored
        .into_iter()
        .take(limit)
        .map(|(_, record)| record.clone())
        .collect()
}

fn score_record(
    query: &str,
    terms: &[&str],
    single_char: bool,
    name: &str,
    stem: &str,
    parent: &str,
) -> Option<Score> {
    let score = Score {
        name_hit: false,
        cell: 0,
        shape: 0,
        name_len: name.chars().count(),
        path_len: parent.chars().count(),
    };

    if let Some((cell, shape)) = best_name_match(query, single_char, name, stem) {
        return Some(Score {
            name_hit: true,
            cell: cell + 10_000,
            shape,
            ..score
        });
    }

    if terms.len() > 1 {
        let mut cell = 5_000;
        let mut shape = 0;
        let mut name_hit = false;
        for term in terms {
            if let Some((name_cell, name_shape)) =
                best_name_match(term, term.chars().count() == 1, name, stem)
            {
                cell += name_cell;
                shape += name_shape;
                name_hit = true;
            } else if let Some((path_cell, path_shape)) =
                best_path_match(term, term.chars().count() == 1, parent)
            {
                cell += path_cell;
                shape += path_shape;
            } else {
                return None;
            }
        }
        return Some(Score {
            name_hit,
            cell,
            shape,
            ..score
        });
    }

    let (path_cell, path_shape) = best_path_match(query, single_char, parent)?;
    Some(Score {
        cell: path_cell,
        shape: path_shape,
        ..score
    })
}

fn best_name_match(
    query: &str,
    single_char: bool,
    name: &str,
    stem: &str,
) -> Option<(i64, i64)> {
    let direct = match_candidate(query, single_char, name, SearchAliasRole::Name);
    let stem_match = match_candidate(query, single_char, stem, SearchAliasRole::Name);
    match (direct, stem_match) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn best_path_match(query: &str, single_char: bool, parent: &str) -> Option<(i64, i64)> {
    match_candidate(query, single_char, parent, SearchAliasRole::Owner)
}

fn match_candidate(
    query: &str,
    single_char: bool,
    candidate: &str,
    role: SearchAliasRole,
) -> Option<(i64, i64)> {
    if single_char {
        let offset = candidate.find(query)?;
        let shape = crate::core::fuzzy::FuzzyMatch {
            tier: MatchTier::Substring,
            offset: candidate[..offset].chars().count(),
            query_len: query.chars().count(),
            candidate_len: candidate.chars().count(),
            spread: 0,
        }
        .shape();
        return Some((cell_for(role, MatchTier::Substring), shape));
    }
    let matched = crate::core::fuzzy::match_query(query, candidate)?;
    Some((cell_for(role, matched.tier), matched.shape()))
}
