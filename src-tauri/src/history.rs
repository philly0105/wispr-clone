use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const MAX_ENTRIES: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HistoryEntry {
    pub id: String,
    pub text: String,
    pub created_at: i64,
    pub duration_ms: u64,
}

fn history_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("wispr-clone")
        .join("history.json")
}

fn load_all() -> Result<Vec<HistoryEntry>> {
    let path = history_path();
    if !path.exists() {
        return Ok(Vec::new());
    }
    let data = std::fs::read_to_string(&path)?;
    Ok(serde_json::from_str(&data).unwrap_or_default())
}

fn save_all(entries: &[HistoryEntry]) -> Result<()> {
    let path = history_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(entries)?)?;
    Ok(())
}

pub fn list() -> Vec<HistoryEntry> {
    load_all().unwrap_or_default()
}

pub fn push(text: String, duration_ms: u64) -> Result<HistoryEntry> {
    let created_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    let entry = HistoryEntry {
        id: created_at.to_string(),
        text,
        created_at,
        duration_ms,
    };

    let mut entries = load_all().unwrap_or_default();
    entries.insert(0, entry.clone());
    entries.truncate(MAX_ENTRIES);
    save_all(&entries)?;
    Ok(entry)
}

pub fn delete(id: &str) -> Result<()> {
    let mut entries = load_all()?;
    entries.retain(|e| e.id != id);
    save_all(&entries)?;
    Ok(())
}

pub fn clear() -> Result<()> {
    save_all(&[])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_and_list_round_trip() {
        let _ = clear();
        let entry = push("hello world".to_string(), 1200).unwrap();
        let entries = list();
        assert_eq!(entries[0].text, "hello world");
        assert_eq!(entries[0].id, entry.id);
        let _ = delete(&entry.id);
    }
}