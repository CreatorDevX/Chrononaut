use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::events::{Event, EventRecord, Hash};

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub path: PathBuf,
    pub content_hash: Hash,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub timestamp: i64,
    pub event_id: i64,
    pub files: HashMap<PathBuf, FileEntry>,
}

impl Snapshot {
    pub fn empty(timestamp: i64, event_id: i64) -> Self {
        Self {
            timestamp,
            event_id,
            files: HashMap::new(),
        }
    }

    pub fn from_events(events: &[EventRecord]) -> Self {
        let mut files = HashMap::new();
        let mut timestamp = 0i64;
        let mut event_id = 0i64;

        for record in events {
            timestamp = record.timestamp;
            event_id = record.id;

            match &record.event {
                Event::CreateFile { path, content_hash, size } => {
                    files.insert(path.clone(), FileEntry {
                        path: path.clone(),
                        content_hash: *content_hash,
                        size: *size,
                    });
                }
                Event::DeleteFile { path } => {
                    files.remove(path);
                }
                Event::RenameFile { from, to } => {
                    if let Some(entry) = files.remove(from) {
                        let mut new_entry = entry;
                        new_entry.path = to.clone();
                        files.insert(to.clone(), new_entry);
                    }
                }
                Event::MoveFile { from, to } => {
                    if let Some(entry) = files.remove(from) {
                        let mut new_entry = entry;
                        new_entry.path = to.clone();
                        files.insert(to.clone(), new_entry);
                    }
                }
                Event::ModifyChunk { path, new_hash, new_len, .. } => {
                    if let Some(entry) = files.get_mut(path) {
                        entry.content_hash = *new_hash;
                        entry.size = *new_len;
                    }
                }
                _ => {}
            }
        }

        Self {
            timestamp,
            event_id,
            files,
        }
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    pub fn total_size(&self) -> u64 {
        self.files.values().map(|f| f.size).sum()
    }

    pub fn get_file(&self, path: &Path) -> Option<&FileEntry> {
        self.files.get(path)
    }

    pub fn list_files(&self) -> Vec<&FileEntry> {
        self.files.values().collect()
    }
}
