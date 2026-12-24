use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Visit {
    pub anchor: f64,
    pub opened_at: f64,
    #[serde(default)]
    pub search_terms: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Usage {
    pub frecency: f64,
    pub search_terms: Vec<String>,
}

impl Usage {
    pub fn unused() -> Self {
        Self {
            frecency: 1.0,
            search_terms: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FrecencyStore {
    #[serde(default)]
    pub visits: HashMap<String, Visit>,
}

impl FrecencyStore {
    pub const HALF_LIFE: f64 = 10.0 * 86_400.0;
    pub const VISIT_WEIGHT: f64 = 100.0;
    pub const TERM_WINDOW: f64 = 408.0 * 3_600.0;
    pub const TERM_LIMIT: usize = 3;
    pub const QUERY_LIMIT: usize = 64;

    fn decay() -> f64 {
        std::f64::consts::LN_2 / Self::HALF_LIFE
    }

    pub fn usage(&self, key: &str, now: f64) -> Usage {
        let Some(visit) = self.visits.get(key) else {
            return Usage::unused();
        };
        let frecency = Self::frecency_at(visit.anchor, now);
        let recent = frecency > 1.0 && now - visit.opened_at < Self::TERM_WINDOW;
        Usage {
            frecency,
            search_terms: if recent {
                visit.search_terms.clone()
            } else {
                Vec::new()
            },
        }
    }

    pub fn record(&mut self, key: &str, query: &str, now: f64) {
        if key.is_empty() {
            return;
        }
        let current = self.usage(key, now);
        let score = current.frecency + Self::VISIT_WEIGHT;
        let anchor = now + score.ln() / Self::decay();
        let term = normalize_term(query);

        let visit = self.visits.entry(key.to_string()).or_insert(Visit {
            anchor,
            opened_at: now,
            search_terms: Vec::new(),
        });
        visit.anchor = anchor;
        visit.opened_at = now;
        if let Some(term) = term {
            visit.search_terms.retain(|existing| existing != &term);
            visit.search_terms.push(term);
            let overflow = visit.search_terms.len().saturating_sub(Self::TERM_LIMIT);
            if overflow > 0 {
                visit.search_terms.drain(0..overflow);
            }
        }
    }

    pub fn reset(&mut self, key: &str) {
        self.visits.remove(key);
    }

    pub fn prune(&mut self, now: f64) {
        self.visits.retain(|_, visit| visit.anchor > now);
    }

    fn frecency_at(anchor: f64, now: f64) -> f64 {
        if anchor > now {
            ((anchor - now) * Self::decay()).exp()
        } else {
            1.0
        }
    }
}

fn normalize_term(query: &str) -> Option<String> {
    let term = query
        .chars()
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if term.is_empty() {
        return None;
    }
    Some(term.chars().take(FrecencyStore::QUERY_LIMIT).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visits_add_weight_and_decay() {
        let mut store = FrecencyStore::default();
        let now = 1_000_000.0;
        assert_eq!(store.usage("app:code", now).frecency, 1.0);
        store.record("app:code", "code", now);
        assert!((store.usage("app:code", now).frecency - 101.0).abs() < 1e-6);
        let later = now + FrecencyStore::HALF_LIFE;
        assert!((store.usage("app:code", later).frecency - 50.5).abs() < 1e-6);
    }

    #[test]
    fn recent_terms_are_bounded_and_expire() {
        let mut store = FrecencyStore::default();
        let now = 1_000_000.0;
        for term in ["one", "two", "three", "four"] {
            store.record("app:code", term, now);
        }
        let usage = store.usage("app:code", now);
        assert_eq!(usage.search_terms, vec!["two", "three", "four"]);
        let expired = now + FrecencyStore::TERM_WINDOW + 1.0;
        assert!(store.usage("app:code", expired).search_terms.is_empty());
    }
}
