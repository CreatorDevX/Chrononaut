use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub type EventId = i64;
pub type Hash = [u8; 32];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Event {
    // File Operations
    CreateFile {
        path: PathBuf,
        content_hash: Hash,
        size: u64,
    },
    DeleteFile {
        path: PathBuf,
    },
    RenameFile {
        from: PathBuf,
        to: PathBuf,
    },
    MoveFile {
        from: PathBuf,
        to: PathBuf,
    },

    // Chunk Operations
    ModifyChunk {
        path: PathBuf,
        offset: u64,
        old_hash: Option<Hash>,
        new_hash: Hash,
        old_len: Option<u64>,
        new_len: u64,
    },

    // Semantic Operations
    MoveFunction {
        from_file: PathBuf,
        from_offset: u64,
        to_file: PathBuf,
        to_offset: u64,
        function_name: String,
    },

    // Time Travel
    Undo {
        target_event_id: EventId,
    },
    Redo {
        target_event_id: EventId,
    },

    // Branching
    Branch {
        name: String,
        from_event_id: EventId,
    },
    Merge {
        from_branch: String,
        into_branch: String,
        strategy: MergeStrategy,
    },

    // Checkpoints
    Checkpoint {
        name: Option<String>,
        snapshot_hash: Hash,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum MergeStrategy {
    Theirs,
    Ours,
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventRecord {
    pub id: EventId,
    pub timestamp: i64,
    pub branch: String,
    pub parent_event_id: Option<EventId>,
    pub event: Event,
    pub checksum: Hash,
}

impl EventRecord {
    pub fn new(
        id: EventId,
        timestamp: i64,
        branch: String,
        parent_event_id: Option<EventId>,
        event: Event,
    ) -> Self {
        let checksum = compute_checksum(&event);
        Self {
            id,
            timestamp,
            branch,
            parent_event_id,
            event,
            checksum,
        }
    }
}

fn compute_checksum(event: &Event) -> Hash {
    let data = bincode::serialize(event).expect("Failed to serialize event");
    blake3::hash(&data).into()
}
