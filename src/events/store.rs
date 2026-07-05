use rusqlite::{params, Connection, Result as SqlResult};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use super::types::{Event, EventId, EventRecord};

pub struct EventStore {
    conn: Connection,
}

impl EventStore {
    pub fn open(path: &Path) -> SqlResult<Self> {
        let conn = Connection::open(path)?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> SqlResult<()> {
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS events (
                id              INTEGER PRIMARY KEY,
                timestamp       INTEGER NOT NULL,
                branch          TEXT NOT NULL DEFAULT 'main',
                parent_event_id INTEGER REFERENCES events(id),
                event_type      TEXT NOT NULL,
                event_data      BLOB NOT NULL,
                checksum        BLOB NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_events_timestamp ON events(timestamp);
            CREATE INDEX IF NOT EXISTS idx_events_branch ON events(branch);
            CREATE INDEX IF NOT EXISTS idx_events_type ON events(event_type);
            ",
        )?;
        Ok(())
    }

    pub fn append(&self, branch: &str, parent_event_id: Option<EventId>, event: &Event) -> SqlResult<EventId> {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos() as i64;

        let next_id = self.next_id()?;
        let record = EventRecord::new(next_id, timestamp, branch.to_string(), parent_event_id, event.clone());

        let event_type = serde_json::to_string(event).unwrap();
        let event_data = bincode::serialize(event).unwrap();

        self.conn.execute(
            "INSERT INTO events (id, timestamp, branch, parent_event_id, event_type, event_data, checksum)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![record.id, record.timestamp, record.branch, record.parent_event_id, event_type, event_data, record.checksum.to_vec()],
        )?;

        Ok(record.id)
    }

    fn next_id(&self) -> SqlResult<EventId> {
        let mut stmt = self.conn.prepare("SELECT COALESCE(MAX(id), 0) + 1 FROM events")?;
        let mut rows = stmt.query_map([], |row| row.get::<_, i64>(0))?;
        match rows.next() {
            Some(row) => Ok(row?),
            None => Ok(1),
        }
    }

    pub fn get(&self, id: EventId) -> SqlResult<Option<EventRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, timestamp, branch, parent_event_id, event_data, checksum
             FROM events WHERE id = ?1",
        )?;

        let mut rows = stmt.query_map(params![id], |row| {
            let id: i64 = row.get(0)?;
            let timestamp: i64 = row.get(1)?;
            let branch: String = row.get(2)?;
            let parent_event_id: Option<i64> = row.get(3)?;
            let event_data: Vec<u8> = row.get(4)?;
            let checksum: Vec<u8> = row.get(5)?;

            let event: Event = bincode::deserialize(&event_data).unwrap();
            let mut hash = [0u8; 32];
            hash.copy_from_slice(&checksum);

            Ok(EventRecord {
                id,
                timestamp,
                branch,
                parent_event_id,
                event,
                checksum: hash,
            })
        })?;

        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    pub fn list_events(
        &self,
        branch: Option<&str>,
        since: Option<i64>,
        limit: Option<i64>,
    ) -> SqlResult<Vec<EventRecord>> {
        let mut query = String::from(
            "SELECT id, timestamp, branch, parent_event_id, event_data, checksum
             FROM events WHERE 1=1",
        );

        if branch.is_some() {
            query.push_str(" AND branch = ?1");
        }
        if since.is_some() {
            query.push_str(" AND timestamp >= ?2");
        }

        query.push_str(" ORDER BY id ASC");

        if limit.is_some() {
            query.push_str(" LIMIT ?3");
        }

        let mut stmt = self.conn.prepare(&query)?;

        let rows = stmt.query_map(rusqlite::params![branch, since, limit], |row| {
            let id: i64 = row.get(0)?;
            let timestamp: i64 = row.get(1)?;
            let branch: String = row.get(2)?;
            let parent_event_id: Option<i64> = row.get(3)?;
            let event_data: Vec<u8> = row.get(4)?;
            let checksum: Vec<u8> = row.get(5)?;

            let event: Event = bincode::deserialize(&event_data).unwrap();
            let mut hash = [0u8; 32];
            hash.copy_from_slice(&checksum);

            Ok(EventRecord {
                id,
                timestamp,
                branch,
                parent_event_id,
                event,
                checksum: hash,
            })
        })?;

        let mut events = Vec::new();
        for row in rows {
            events.push(row?);
        }

        Ok(events)
    }

    pub fn latest_event_id(&self, branch: &str) -> SqlResult<Option<EventId>> {
        let mut stmt = self.conn.prepare(
            "SELECT MAX(id) FROM events WHERE branch = ?1",
        )?;

        let mut rows = stmt.query_map(params![branch], |row| {
            row.get::<_, Option<i64>>(0)
        })?;

        match rows.next() {
            Some(row) => Ok(row?),
            None => Ok(None),
        }
    }
}
