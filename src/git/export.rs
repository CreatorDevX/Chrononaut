use git2::{Repository, Signature, Oid};
use std::path::Path;

use crate::events::EventStore;
use crate::projection::Snapshot;

pub struct GitExporter<'a> {
    repo: &'a Repository,
}

impl<'a> GitExporter<'a> {
    pub fn new(repo: &'a Repository) -> Self {
        Self { repo }
    }

    pub fn commit_snapshot(
        &self,
        snapshot: &Snapshot,
        message: &str,
        author_name: &str,
        author_email: &str,
    ) -> Result<Oid, git2::Error> {
        let signature = Signature::now(author_name, author_email)?;

        let mut index = self.repo.index()?;
        index.clear()?;

        for file in snapshot.list_files() {
            let blob_content = self.read_blob_content(&file.content_hash);
            let _blob_oid = self.repo.blob(&blob_content)?;
            index.add_path(file.path.as_path())?;
            index.write()?;
        }

        let tree_oid = index.write_tree()?;
        let tree = self.repo.find_tree(tree_oid)?;

        let head = self.repo.head().ok();
        let parent = head.as_ref().and_then(|h| h.peel_to_commit().ok());

        let parents: Vec<&git2::Commit> = match &parent {
            Some(p) => vec![p],
            None => vec![],
        };

        let commit_oid = self.repo.commit(
            Some("HEAD"),
            &signature,
            &signature,
            message,
            &tree,
            &parents,
        )?;

        Ok(commit_oid)
    }

    pub fn commit_events(
        &self,
        store: &EventStore,
        event_ids: &[i64],
        message: &str,
        author_name: &str,
        author_email: &str,
    ) -> Result<Oid, git2::Error> {
        let mut events = Vec::new();
        for &id in event_ids {
            if let Some(record) = store.get(id).map_err(|e| git2::Error::from_str(&e.to_string()))? {
                events.push(record);
            }
        }

        let snapshot = Snapshot::from_events(&events);
        self.commit_snapshot(&snapshot, message, author_name, author_email)
    }

    fn read_blob_content(&self, hash: &[u8; 32]) -> Vec<u8> {
        let chrononaut_dir = Path::new(".chrononaut");
        let chunk_store = crate::storage::chunk_store::ChunkStore::open(chrononaut_dir);
        chunk_store.get(hash).unwrap_or_default()
    }
}
