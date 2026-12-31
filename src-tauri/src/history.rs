use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_HISTORY_ENTRIES: usize = 500;
static ID_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub text: String,
    /// Unix timestamp in milliseconds.
    pub created_at: u64,
    /// Length of the source recording.
    pub duration_ms: u32,
    /// Time spent converting speech to text.
    #[serde(default)]
    pub elapsed_ms: Option<u64>,
    /// `dictation` for the global hotkey flow, `test` for the in-app test page.
    #[serde(default = "default_source")]
    pub source: String,
}

fn default_source() -> String {
    "dictation".to_string()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn next_id(now: u64) -> String {
    let seq = ID_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    format!("{now:x}-{seq:x}")
}

#[derive(Default)]
pub struct HistoryStore {
    pub entries: Vec<HistoryEntry>,
}

impl HistoryStore {
    pub fn load(path: &Path) -> Self {
        let entries = fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Vec<HistoryEntry>>(&raw).ok())
            .unwrap_or_default();
        Self {
            entries: entries.into_iter().take(MAX_HISTORY_ENTRIES).collect(),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let raw = serde_json::to_string_pretty(&self.entries)
            .map_err(|e| format!("ذخیرهٔ تاریخچه نشد: {e}"))?;
        fs::write(path, raw).map_err(|e| format!("ذخیرهٔ تاریخچه نشد: {e}"))
    }

    pub fn add(&mut self, text: String, duration_ms: u32, elapsed_ms: u64, source: &str) -> HistoryEntry {
        let now = now_ms();
        let entry = HistoryEntry {
            id: next_id(now),
            text,
            created_at: now,
            duration_ms,
            elapsed_ms: Some(elapsed_ms),
            source: source.to_string(),
        };
        self.entries.insert(0, entry.clone());
        self.entries.truncate(MAX_HISTORY_ENTRIES);
        entry
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.id != id);
        self.entries.len() != before
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_add_remove_clear_and_persist() {
        let dir = std::env::temp_dir().join(format!("ava-history-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.json");
        let _ = fs::remove_file(&path);

        let mut store = HistoryStore::load(&path);
        let first = store.add("سلام دنیا".into(), 1200, 180, "dictation");
        let second = store.add("تست دوم".into(), 900, 140, "test");
        assert_eq!(store.entries.len(), 2);
        assert_eq!(store.entries[0].id, second.id);
        assert_ne!(first.id, second.id);
        store.save(&path).unwrap();

        let mut loaded = HistoryStore::load(&path);
        assert_eq!(loaded.entries, store.entries);
        assert!(loaded.remove(&first.id));
        assert_eq!(loaded.entries.len(), 1);
        loaded.clear();
        assert!(loaded.entries.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_is_capped() {
        let mut store = HistoryStore::default();
        for i in 0..(MAX_HISTORY_ENTRIES + 12) {
            store.add(format!("متن {i}"), 500, 50, "dictation");
        }
        assert_eq!(store.entries.len(), MAX_HISTORY_ENTRIES);
        assert_eq!(store.entries[0].text, format!("متن {}", MAX_HISTORY_ENTRIES + 11));
    }
}
