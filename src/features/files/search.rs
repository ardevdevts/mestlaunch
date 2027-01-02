use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::Arc;

use crate::core::fuzzy::{MatchTier, normalize};
use crate::core::path::glob_path;
use crate::core::ranking::{SearchAliasRole, cell_for};
use crate::features::files::model::FileRecord;

#[derive(Clone, Copy, Debug)]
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
    let Some(mut run) = SearchRun::new(records, query, limit) else {
        return Vec::new();
    };
    run.advance(usize::MAX);
    run.results()
}

/// Incremental bounded top-K search over a file snapshot.
///
/// The heap never holds more than `limit` matches, so a broad query cannot
/// allocate one entry per matching file. Callers can advance it in chunks to
/// stream partial results without blocking the UI thread.
pub(crate) struct SearchRun<'a> {
    query: String,
    terms: Vec<String>,
    single_char: bool,
    records: &'a [FileRecord],
    limit: usize,
    cursor: usize,
    heap: BinaryHeap<HeapCandidate<'a>>,
}

struct HeapCandidate<'a> {
    score: Score,
    record: &'a FileRecord,
}

impl<'a> SearchRun<'a> {
    pub(crate) fn new(records: &'a [FileRecord], query: &str, limit: usize) -> Option<Self> {
        let query = normalize(query);
        if query.is_empty() || limit == 0 {
            return None;
        }
        let terms: Vec<String> = query.split_whitespace().map(str::to_string).collect();
        let single_char = query.chars().count() == 1;
        Some(Self {
            query,
            terms,
            single_char,
            records,
            limit,
            cursor: 0,
            heap: BinaryHeap::new(),
        })
    }

    #[allow(dead_code)]
    pub(crate) fn is_finished(&self) -> bool {
        self.cursor >= self.records.len()
    }

    /// Scans at most `max_records` more records. Returns true when the current
    /// top-K set changed.
    pub(crate) fn advance(&mut self, max_records: usize) -> bool {
        let end = self
            .cursor
            .saturating_add(max_records)
            .min(self.records.len());
        let mut changed = false;
        for record in &self.records[self.cursor..end] {
            let name = normalize(record.name().as_ref());
            let stem = normalize(record.stem().as_ref());
            let parent = normalize(&glob_path(record.parent()));
            let Some(score) = score_record(
                &self.query,
                &self.terms,
                self.single_char,
                &name,
                &stem,
                &parent,
            ) else {
                continue;
            };
            let candidate = HeapCandidate { score, record };
            if self.heap.len() < self.limit {
                self.heap.push(candidate);
                changed = true;
            } else if let Some(worst) = self.heap.peek() {
                if compare_candidates(&candidate, worst) == Ordering::Less {
                    self.heap.pop();
                    self.heap.push(candidate);
                    changed = true;
                }
            }
        }
        self.cursor = end;
        changed
    }

    pub(crate) fn results(&self) -> Vec<FileRecord> {
        let mut candidates: Vec<&HeapCandidate<'a>> = self.heap.iter().collect();
        candidates.sort_by(|a, b| compare_candidates(a, b));
        candidates
            .into_iter()
            .map(|candidate| candidate.record.clone())
            .collect()
    }

    #[allow(dead_code)]
    pub(crate) fn results_arc(&self) -> Arc<Vec<FileRecord>> {
        Arc::new(self.results())
    }
}

/// One-record-at-a-time top-K scorer for rows streamed from the SQLite index.
///
/// The database stores normalized name/stem/parent columns so a query never
/// needs to hydrate the whole index into RAM to rank matches.
pub(crate) struct StoredQuery {
    query: String,
    terms: Vec<String>,
    single_char: bool,
    limit: usize,
    heap: BinaryHeap<OwnedCandidate>,
}

struct OwnedCandidate {
    score: Score,
    record: FileRecord,
}

impl StoredQuery {
    pub(crate) fn new(query: &str, limit: usize) -> Option<Self> {
        let query = normalize(query);
        if query.is_empty() || limit == 0 {
            return None;
        }
        let terms: Vec<String> = query.split_whitespace().map(str::to_string).collect();
        let single_char = query.chars().count() == 1;
        Some(Self {
            query,
            terms,
            single_char,
            limit,
            heap: BinaryHeap::new(),
        })
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.heap.is_empty()
    }

    pub(crate) fn push(
        &mut self,
        record: FileRecord,
        name_norm: &str,
        stem_norm: &str,
        parent_norm: &str,
    ) {
        let Some(score) = score_record(
            &self.query,
            &self.terms,
            self.single_char,
            name_norm,
            stem_norm,
            parent_norm,
        ) else {
            return;
        };
        let candidate = OwnedCandidate { score, record };
        if self.heap.len() < self.limit {
            self.heap.push(candidate);
        } else if let Some(worst) = self.heap.peek() {
            if compare_owned(&candidate, worst) == Ordering::Less {
                self.heap.pop();
                self.heap.push(candidate);
            }
        }
    }

    pub(crate) fn results(self) -> Vec<FileRecord> {
        let mut candidates: Vec<OwnedCandidate> = self.heap.into_vec();
        candidates.sort_by(compare_owned);
        candidates.into_iter().map(|candidate| candidate.record).collect()
    }
}

fn compare_owned(a: &OwnedCandidate, b: &OwnedCandidate) -> Ordering {
    compare_scored(&a.score, &a.record, &b.score, &b.record)
}

impl PartialEq for OwnedCandidate {
    fn eq(&self, other: &Self) -> bool {
        compare_owned(self, other) == Ordering::Equal
    }
}

impl Eq for OwnedCandidate {}

impl PartialOrd for OwnedCandidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OwnedCandidate {
    fn cmp(&self, other: &Self) -> Ordering {
        compare_owned(self, other)
    }
}

/// Orders candidates from best to worst. Compatibility with the legacy sort
/// closure is intentional: `Ordering::Greater` means `a` is worse than `b`, so
/// it is also the natural max-heap ordering for keeping only the top K rows.
fn compare_candidates(a: &HeapCandidate<'_>, b: &HeapCandidate<'_>) -> Ordering {
    compare_scored(&a.score, a.record, &b.score, b.record)
}

fn compare_scored(
    a_score: &Score,
    a_record: &FileRecord,
    b_score: &Score,
    b_record: &FileRecord,
) -> Ordering {
    b_score
        .name_hit
        .cmp(&a_score.name_hit)
        .then_with(|| b_score.cell.cmp(&a_score.cell))
        .then_with(|| b_score.shape.cmp(&a_score.shape))
        .then_with(|| a_score.name_len.cmp(&b_score.name_len))
        .then_with(|| a_score.path_len.cmp(&b_score.path_len))
        .then_with(|| compare_record_keys(a_record, b_record))
}

fn compare_record_keys(a: &FileRecord, b: &FileRecord) -> Ordering {
    #[cfg(windows)]
    {
        a.key().cmp(&b.key())
    }
    #[cfg(not(windows))]
    {
        a.path.as_os_str().cmp(b.path.as_os_str())
    }
}

impl PartialEq for HeapCandidate<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for HeapCandidate<'_> {}

impl PartialOrd for HeapCandidate<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HeapCandidate<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        compare_candidates(self, other)
    }
}

fn score_record(
    query: &str,
    terms: &[String],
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
            let single = term.chars().count() == 1;
            if let Some((name_cell, name_shape)) = best_name_match(term, single, name, stem) {
                cell += name_cell;
                shape += name_shape;
                name_hit = true;
            } else if let Some((path_cell, path_shape)) = best_path_match(term, single, parent) {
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
