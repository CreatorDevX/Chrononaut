use git2::Repository;

use crate::events::{Event, EventStore};

pub struct GitImporter<'a> {
    repo: &'a Repository,
    store: &'a EventStore,
}

impl<'a> GitImporter<'a> {
    pub fn new(repo: &'a Repository, store: &'a EventStore) -> Self {
        Self { repo, store }
    }

    pub fn import_all(&self) -> Result<u64, git2::Error> {
        let head = self.repo.head()?;
        let commit = head.peel_to_commit()?;

        let mut revwalk = self.repo.revwalk()?;
        revwalk.push(commit.id())?;

        let mut count = 0u64;
        let mut last_event_id = self.store.latest_event_id("main").unwrap_or(Some(0)).unwrap_or(0);

        for oid in revwalk {
            let oid = oid?;
            let _commit = self.repo.find_commit(oid)?;

            let parent_id = if last_event_id > 0 {
                Some(last_event_id)
            } else {
                None
            };

            let _timestamp = _commit.time().seconds() * 1_000_000_000;
            let _message = _commit.message().unwrap_or("");

            let event = Event::Checkpoint {
                name: Some(format!("git:{}", &oid.to_string()[..8])),
                snapshot_hash: oid_to_hash(oid),
            };

            match self.store.append("main", parent_id, &event) {
                Ok(event_id) => {
                    last_event_id = event_id;
                    count += 1;
                    println!("  Imported git commit {} -> event {}", &oid.to_string()[..8], event_id);
                }
                Err(e) => {
                    eprintln!("Failed to import event: {}", e);
                }
            }
        }

        Ok(count)
    }

    pub fn import_range(&self, from: &str, to: &str) -> Result<u64, git2::Error> {
        let from_oid = self.repo.revparse_single(from)?.id();
        let to_oid = self.repo.revparse_single(to)?.id();

        let mut revwalk = self.repo.revwalk()?;
        revwalk.push(to_oid)?;

        let mut count = 0u64;
        let mut last_event_id = self.store.latest_event_id("main").unwrap_or(Some(0)).unwrap_or(0);

        for oid in revwalk {
            let oid = oid?;
            if oid == from_oid {
                break;
            }

            let _commit = self.repo.find_commit(oid)?;

            let parent_id = if last_event_id > 0 {
                Some(last_event_id)
            } else {
                None
            };

            let event = Event::Checkpoint {
                name: Some(format!("git:{}", &oid.to_string()[..8])),
                snapshot_hash: oid_to_hash(oid),
            };

            match self.store.append("main", parent_id, &event) {
                Ok(event_id) => {
                    last_event_id = event_id;
                    count += 1;
                    println!("  Imported git commit {} -> event {}", &oid.to_string()[..8], event_id);
                }
                Err(e) => {
                    eprintln!("Failed to import event: {}", e);
                }
            }
        }

        Ok(count)
    }
}

fn oid_to_hash(oid: git2::Oid) -> [u8; 32] {
    let bytes = oid.as_bytes();
    let mut hash = [0u8; 32];
    hash[..bytes.len().min(32)].copy_from_slice(&bytes[..bytes.len().min(32)]);
    hash
}
