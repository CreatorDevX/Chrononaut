use notify::{Event as NotifyEvent, EventKind, RecommendedWatcher, RecursiveMode, Watcher as NotifyWatcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::events::Event;

pub struct Watcher {
    _watcher: RecommendedWatcher,
    rx: mpsc::Receiver<notify::Result<NotifyEvent>>,
    root: PathBuf,
    recent_deletes: HashMap<PathBuf, Instant>,
}

impl Watcher {
    pub fn new(root: &Path) -> Self {
        let (tx, rx) = mpsc::channel();

        let mut watcher = RecommendedWatcher::new(
            tx,
            notify::Config::default().with_poll_interval(Duration::from_secs(1)),
        )
        .expect("Failed to create watcher");

        watcher
            .watch(root, RecursiveMode::Recursive)
            .expect("Failed to watch directory");

        Self {
            _watcher: watcher,
            rx,
            root: root.to_path_buf(),
            recent_deletes: HashMap::new(),
        }
    }

    pub fn recv(&mut self) -> Option<Event> {
        match self.rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Ok(event)) => self.translate_event(event),
            _ => None,
        }
    }

    fn translate_event(&mut self, event: NotifyEvent) -> Option<Event> {
        match event.kind {
            EventKind::Create(_) => {
                let path = event.paths.first()?.clone();
                if self.should_ignore(&path) {
                    return None;
                }

                if self.recent_deletes.contains_key(&path) {
                    self.recent_deletes.remove(&path);
                    return None;
                }

                let relative = self.relative_path(&path)?;
                let metadata = std::fs::metadata(&path).ok()?;
                let content = std::fs::read(&path).ok()?;
                let content_hash: [u8; 32] = blake3::hash(&content).into();

                Some(Event::CreateFile {
                    path: relative,
                    content_hash,
                    size: metadata.len(),
                })
            }
            EventKind::Remove(_) => {
                let path = event.paths.first()?.clone();
                if self.should_ignore(&path) {
                    return None;
                }

                self.recent_deletes.insert(path.clone(), Instant::now());
                let relative = self.relative_path(&path)?;

                Some(Event::DeleteFile { path: relative })
            }
            EventKind::Modify(_) => {
                let path = event.paths.first()?.clone();
                if self.should_ignore(&path) {
                    return None;
                }

                let relative = self.relative_path(&path)?;
                let content = std::fs::read(&path).ok()?;
                let new_hash: [u8; 32] = blake3::hash(&content).into();

                Some(Event::ModifyChunk {
                    path: relative,
                    offset: 0,
                    old_hash: None,
                    new_hash,
                    old_len: None,
                    new_len: content.len() as u64,
                })
            }
            _ => None,
        }
    }

    fn should_ignore(&self, path: &Path) -> bool {
        let relative = match path.strip_prefix(&self.root) {
            Ok(p) => p,
            Err(_) => return false,
        };

        let components: Vec<_> = relative.components().collect();
        
        for component in &components {
            if let std::path::Component::Normal(name) = component {
                let name_str = name.to_string_lossy();
                
                if name_str == ".chrononaut" {
                    return true;
                }
                if name_str == ".git" {
                    return true;
                }
                if name_str == "node_modules" {
                    return true;
                }
                if name_str == "target" {
                    return true;
                }
                if name_str == "__pycache__" {
                    return true;
                }
                if name_str == ".venv" || name_str == "venv" {
                    return true;
                }
                if name_str == "dist" || name_str == "build" {
                    return true;
                }
                if name_str.starts_with('.') && name_str.ends_with("ignore") {
                    return true;
                }
            }
        }

        false
    }

    fn relative_path(&self, path: &Path) -> Option<PathBuf> {
        path.strip_prefix(&self.root).ok().map(|p| p.to_path_buf())
    }
}
