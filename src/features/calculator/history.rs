use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CalculatorHistoryEntry {
    pub expression: String,
    pub answer: String,
    pub raw: String,
    pub timestamp: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CalculatorHistory {
    #[serde(default)]
    pub entries: Vec<CalculatorHistoryEntry>,
}

impl CalculatorHistory {
    pub const MAX_ENTRIES: usize = 200;
    pub const RETENTION_SECONDS: f64 = 90.0 * 24.0 * 3600.0;

    pub fn record(&mut self, expression: &str, answer: &str, raw: &str, now: f64) {
        let expression = expression.trim();
        if expression.is_empty() || answer.is_empty() {
            return;
        }
        self.entries.retain(|entry| {
            !(entry.expression == expression && entry.answer == answer)
        });
        self.entries.insert(
            0,
            CalculatorHistoryEntry {
                expression: expression.to_string(),
                answer: answer.to_string(),
                raw: raw.to_string(),
                timestamp: now,
            },
        );
        self.prune(now);
    }

    pub fn prune(&mut self, now: f64) {
        let cutoff = now - Self::RETENTION_SECONDS;
        self.entries.retain(|entry| entry.timestamp >= cutoff);
        if self.entries.len() > Self::MAX_ENTRIES {
            self.entries.truncate(Self::MAX_ENTRIES);
        }
    }

    pub fn remove(&mut self, index: usize) -> bool {
        if index < self.entries.len() {
            self.entries.remove(index);
            true
        } else {
            false
        }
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
        let mut history = CalculatorHistory::default();
        history.record("2+2", "4", "4", 100.0);
        history.record("3+3", "6", "6", 200.0);
        history.record("2+2", "4", "4", 300.0);
        assert_eq!(history.entries.len(), 2);
        assert_eq!(history.entries[0].expression, "2+2");
        assert_eq!(history.entries[0].timestamp, 300.0);
    }

    #[test]
    fn prunes_old_entries() {
        let mut history = CalculatorHistory::default();
        history.record("old", "1", "1", 0.0);
        history.record("new", "2", "2", CalculatorHistory::RETENTION_SECONDS + 10.0);
        history.prune(CalculatorHistory::RETENTION_SECONDS + 10.0);
        assert_eq!(history.entries.len(), 1);
        assert_eq!(history.entries[0].expression, "new");
    }
}
