use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::events::EventStore;
use crate::events::Event;
use crate::storage::chunk_store::ChunkStore;
use crate::chunker::fastcdc::Chunker;
use crate::projection::Snapshot;
use crate::watcher::monitor::Watcher;

pub struct Daemon {
    root: PathBuf,
    store: EventStore,
    chunk_store: ChunkStore,
    chunker: Chunker,
    last_snapshot: Snapshot,
    last_git_head: Option<git2::Oid>,
    last_git_check: Instant,
}

impl Daemon {
    pub fn new(root: &Path) -> Self {
        let chrononaut_dir = root.join(".chrononaut");
        std::fs::create_dir_all(&chrononaut_dir).expect("Failed to create .chrononaut directory");

        let events_db = chrononaut_dir.join("stream.db");
        let store = EventStore::open(&events_db).expect("Failed to open event store");

        let chunk_store = ChunkStore::open_with_compression(&chrononaut_dir, 3);
        let chunker = Chunker::default();

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as i64;
        let last_snapshot = Snapshot::empty(now, 0);

        let last_git_head = git2::Repository::open(root)
            .ok()
            .and_then(|repo| {
                let head = repo.head().ok()?;
                let oid = head.target()?;
                Some(oid)
            });

        Self {
            root: root.to_path_buf(),
            store,
            chunk_store,
            chunker,
            last_snapshot,
            last_git_head,
            last_git_check: Instant::now(),
        }
    }

    pub fn run(&mut self) {
        let mut watcher = Watcher::new(&self.root);
        let mut last_event_id = self.store.latest_event_id("main").unwrap_or(Some(0)).unwrap_or(0);

        println!("Chrononaut daemon started, watching: {:?}", self.root);
        println!("Press Ctrl+C to stop");

        loop {
            if let Some(event) = watcher.recv() {
                self.store_event_and_chunks(&event);

                let parent_id = if last_event_id > 0 {
                    Some(last_event_id)
                } else {
                    None
                };

                match self.store.append("main", parent_id, &event) {
                    Ok(event_id) => {
                        println!("  [{}] {:?}", event_id, event);
                        last_event_id = event_id;
                        self.update_snapshot(&event, event_id);
                    }
                    Err(e) => {
                        eprintln!("Failed to record event: {}", e);
                    }
                }
            }

            if self.last_git_check.elapsed() > Duration::from_secs(5) {
                if let Some(new_events) = self.check_git_changes() {
                    for event in &new_events {
                        let parent_id = if last_event_id > 0 {
                            Some(last_event_id)
                        } else {
                            None
                        };

                        match self.store.append("main", parent_id, event) {
                            Ok(event_id) => {
                                println!("  [git] [{}] {:?}", event_id, event);
                                last_event_id = event_id;
                            }
                            Err(e) => {
                                eprintln!("Failed to record git event: {}", e);
                            }
                        }
                    }
                }
                self.last_git_check = Instant::now();
            }

            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn check_git_changes(&mut self) -> Option<Vec<Event>> {
        let repo = git2::Repository::open(&self.root).ok()?;
        let head = repo.head().ok()?;
        let current_oid = head.target()?;

        if self.last_git_head == Some(current_oid) {
            return None;
        }

        let mut events = Vec::new();

        if let Some(last_oid) = self.last_git_head {
            let mut revwalk = repo.revwalk().ok()?;
            revwalk.push(current_oid).ok()?;

            for oid in revwalk.flatten() {
                if oid == last_oid {
                    break;
                }
                let _commit = repo.find_commit(oid).ok()?;
                let snapshot_hash = oid_to_hash(oid);

                events.push(Event::Checkpoint {
                    name: Some(format!("git:{}", &oid.to_string()[..8])),
                    snapshot_hash,
                });
            }
        } else {
            events.push(Event::Checkpoint {
                name: Some(format!("git:{}", &current_oid.to_string()[..8])),
                snapshot_hash: oid_to_hash(current_oid),
            });
        }

        self.last_git_head = Some(current_oid);
        Some(events)
    }

    fn store_event_and_chunks(&self, event: &crate::events::Event) {
        match event {
            crate::events::Event::CreateFile { path, .. } => {
                let full_path = self.root.join(path);
                if let Ok(content) = std::fs::read(&full_path) {
                    let chunks = self.chunker.chunk(&content);
                    for chunk in &chunks {
                        if !self.chunk_store.exists(&chunk.hash) {
                            let chunk_data = &content[chunk.offset as usize..(chunk.offset + chunk.len) as usize];
                            self.chunk_store.store(chunk_data);
                        }
                    }
                }
            }
            crate::events::Event::ModifyChunk { path, .. } => {
                let full_path = self.root.join(path);
                if let Ok(content) = std::fs::read(&full_path) {
                    let chunks = self.chunker.chunk(&content);
                    for chunk in &chunks {
                        if !self.chunk_store.exists(&chunk.hash) {
                            let chunk_data = &content[chunk.offset as usize..(chunk.offset + chunk.len) as usize];
                            self.chunk_store.store(chunk_data);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn update_snapshot(&mut self, event: &crate::events::Event, event_id: i64) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as i64;

        match event {
            crate::events::Event::CreateFile { path, content_hash, size } => {
                self.last_snapshot.files.insert(path.clone(), crate::projection::snapshot::FileEntry {
                    path: path.clone(),
                    content_hash: *content_hash,
                    size: *size,
                });
            }
            crate::events::Event::DeleteFile { path } => {
                self.last_snapshot.files.remove(path);
            }
            crate::events::Event::RenameFile { from, to } => {
                if let Some(mut entry) = self.last_snapshot.files.remove(from) {
                    entry.path = to.clone();
                    self.last_snapshot.files.insert(to.clone(), entry);
                }
            }
            crate::events::Event::MoveFile { from, to } => {
                if let Some(mut entry) = self.last_snapshot.files.remove(from) {
                    entry.path = to.clone();
                    self.last_snapshot.files.insert(to.clone(), entry);
                }
            }
            crate::events::Event::ModifyChunk { path, new_hash, new_len, .. } => {
                if let Some(entry) = self.last_snapshot.files.get_mut(path) {
                    entry.content_hash = *new_hash;
                    entry.size = *new_len;
                }
            }
            _ => {}
        }

        self.last_snapshot.timestamp = now;
        self.last_snapshot.event_id = event_id;
    }
}

fn oid_to_hash(oid: git2::Oid) -> [u8; 32] {
    let bytes = oid.as_bytes();
    let mut hash = [0u8; 32];
    hash[..bytes.len().min(32)].copy_from_slice(&bytes[..bytes.len().min(32)]);
    hash
}
