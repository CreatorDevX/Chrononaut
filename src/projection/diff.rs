use std::path::PathBuf;

use super::snapshot::Snapshot;

#[derive(Debug, Clone)]
pub struct Diff {
    pub added: Vec<DiffEntry>,
    pub modified: Vec<DiffEntry>,
    pub removed: Vec<DiffEntry>,
}

#[derive(Debug, Clone)]
pub struct DiffEntry {
    pub path: PathBuf,
    pub old_hash: Option<[u8; 32]>,
    pub new_hash: Option<[u8; 32]>,
    pub old_size: Option<u64>,
    pub new_size: Option<u64>,
}

impl Diff {
    pub fn between(old: &Snapshot, new: &Snapshot) -> Self {
        let mut added = Vec::new();
        let mut modified = Vec::new();
        let mut removed = Vec::new();

        for (path, new_entry) in &new.files {
            match old.files.get(path) {
                Some(old_entry) => {
                    if old_entry.content_hash != new_entry.content_hash {
                        modified.push(DiffEntry {
                            path: path.clone(),
                            old_hash: Some(old_entry.content_hash),
                            new_hash: Some(new_entry.content_hash),
                            old_size: Some(old_entry.size),
                            new_size: Some(new_entry.size),
                        });
                    }
                }
                None => {
                    added.push(DiffEntry {
                        path: path.clone(),
                        old_hash: None,
                        new_hash: Some(new_entry.content_hash),
                        old_size: None,
                        new_size: Some(new_entry.size),
                    });
                }
            }
        }

        for (path, old_entry) in &old.files {
            if !new.files.contains_key(path) {
                removed.push(DiffEntry {
                    path: path.clone(),
                    old_hash: Some(old_entry.content_hash),
                    new_hash: None,
                    old_size: Some(old_entry.size),
                    new_size: None,
                });
            }
        }

        Self {
            added,
            modified,
            removed,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.modified.is_empty() && self.removed.is_empty()
    }

    pub fn summary(&self) -> String {
        format!(
            "added: {}, modified: {}, removed: {}",
            self.added.len(),
            self.modified.len(),
            self.removed.len()
        )
    }
}
