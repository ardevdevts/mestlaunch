use serde::{Deserialize, Serialize};

use super::model::{ClipboardFilter, ClipboardItem};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ClipboardStore {
    #[serde(default)]
    pub items: Vec<ClipboardItem>,
}

impl ClipboardStore {
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn pinned_count(&self) -> usize {
        self.items.iter().filter(|item| item.pinned).count()
    }

    pub fn get(&self, id: &str) -> Option<&ClipboardItem> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut ClipboardItem> {
        self.items.iter_mut().find(|item| item.id == id)
    }

    pub fn find_by_fingerprint(&self, fingerprint: &str) -> Option<&ClipboardItem> {
        self.items
            .iter()
            .find(|item| item.fingerprint == fingerprint)
    }

    pub fn remove(&mut self, id: &str) -> Option<ClipboardItem> {
        let index = self.items.iter().position(|item| item.id == id)?;
        Some(self.items.remove(index))
    }

    pub fn toggle_pin(&mut self, id: &str) -> Option<bool> {
        let item = self.get_mut(id)?;
        item.pinned = !item.pinned;
        Some(item.pinned)
    }

    pub fn rename(&mut self, id: &str, name: &str) -> bool {
        let Some(item) = self.get_mut(id) else {
            return false;
        };
        let name = name.trim();
        item.custom_name = if name.is_empty() {
            None
        } else {
            Some(name.to_string())
        };
        true
    }

    pub fn clear(&mut self) -> Vec<ClipboardItem> {
        std::mem::take(&mut self.items)
    }

    pub fn delete_older_than(&mut self, cutoff: f64) -> Vec<ClipboardItem> {
        let mut removed = Vec::new();
        let mut kept = Vec::with_capacity(self.items.len());
        for item in self.items.drain(..) {
            if !item.pinned && item.captured_at < cutoff {
                removed.push(item);
            } else {
                kept.push(item);
            }
        }
        self.items = kept;
        removed
    }

    pub fn prune(&mut self, max_items: usize, retention_days: u32, now: f64) -> Vec<ClipboardItem> {
        let mut removed = Vec::new();
        if retention_days > 0 {
            let cutoff = now - retention_days as f64 * 86_400.0;
            removed.extend(self.delete_older_than(cutoff));
        }
        let max_items = max_items.max(1);
        while self.items.len() > max_items {
            let Some(index) = self
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| !item.pinned)
                .min_by(|(_, a), (_, b)| {
                    a.captured_at
                        .partial_cmp(&b.captured_at)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(index, _)| index)
            else {
                break;
            };
            removed.push(self.items.remove(index));
        }
        removed
    }

    pub fn sorted(&self) -> Vec<&ClipboardItem> {
        let mut items: Vec<&ClipboardItem> = self.items.iter().collect();
        items.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| {
                    b.captured_at
                        .partial_cmp(&a.captured_at)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| a.id.cmp(&b.id))
        });
        items
    }

    pub fn filtered(&self, query: &str, filter: ClipboardFilter) -> Vec<ClipboardItem> {
        self.sorted()
            .into_iter()
            .filter(|item| filter.matches(item.kind) && item.matches_query(query))
            .cloned()
            .collect()
    }
}
