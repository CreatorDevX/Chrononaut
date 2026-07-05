use crate::cluster::signals::Signal;
use crate::cluster::graph::SimilarityGraph;
use crate::events::EventRecord;
use std::collections::{HashMap, HashSet};

pub struct CoChangeSignal {
    pub window_hours: i64,
    pub min_co_change_count: usize,
    pub similarity_threshold: f64,
}

impl CoChangeSignal {
    pub fn new(window_hours: i64, min_co_change_count: usize) -> Self {
        Self {
            window_hours,
            min_co_change_count,
            similarity_threshold: 0.6,
        }
    }
}

impl Signal for CoChangeSignal {
    fn calculate(&self, graph: &mut SimilarityGraph, events: &[EventRecord]) {
        let mut file_events: HashMap<String, HashSet<i64>> = HashMap::new();
        let mut path_to_file: HashMap<String, String> = HashMap::new();

        for event in events {
            if let Some(path) = extract_file_path(&event.event) {
                let normalized_path = normalize_path(&path);
                file_events.entry(normalized_path.clone()).or_default().insert(event.id);
                path_to_file.insert(event.id.to_string(), normalized_path);
            }
        }

        let mut co_change_counts: HashMap<(String, String), usize> = HashMap::new();

        let mut timeframe_events: HashMap<i64, HashSet<i64>> = HashMap::new();
        for event in events {
            let timeframe = event.timestamp / (self.window_hours * 3600);
            timeframe_events.entry(timeframe).or_default().insert(event.id);
        }

        for events_in_timeframe in timeframe_events.values() {
            let event_vec: Vec<i64> = events_in_timeframe.iter().copied().collect();
            for i in 0..event_vec.len() {
                for j in (i + 1)..event_vec.len() {
                    let event_i = event_vec[i];
                    let event_j = event_vec[j];

                    let path_i = path_to_file.get(&event_i.to_string());
                    let path_j = path_to_file.get(&event_j.to_string());

                    if let (Some(path_i_str), Some(path_j_str)) = (path_i, path_j) {
                        if path_i_str == path_j_str {
                            continue;
                        }

                        let key = if path_i_str < path_j_str {
                            (path_i_str.clone(), path_j_str.clone())
                        } else {
                            (path_j_str.clone(), path_i_str.clone())
                        };

                        *co_change_counts.entry(key).or_insert(0) += 1;
                    }
                }
            }
        }

        for ((path_a, path_b), count) in &co_change_counts {
            if *count < self.min_co_change_count {
                continue;
            }

            let dir_a = get_parent_directory(path_a);
            let dir_b = get_parent_directory(path_b);

            let mut similarity = 0.0;

            if dir_a == dir_b {
                similarity += 0.3;
            }

            similarity += (*count as f64).ln() * 0.2;

            if similarity < self.similarity_threshold {
                continue;
            }

            let events_a: Vec<i64> = events.iter()
                .filter(|e| path_to_file.get(&e.id.to_string()).map(|s| s.as_str()) == Some(path_a.as_str()))
                .map(|e| e.id)
                .collect();
            let events_b: Vec<i64> = events.iter()
                .filter(|e| path_to_file.get(&e.id.to_string()).map(|s| s.as_str()) == Some(path_b.as_str()))
                .map(|e| e.id)
                .collect();

            for &eid_a in &events_a {
                for &eid_b in &events_b {
                    if eid_a != eid_b {
                        graph.add_edge(eid_a, eid_b, similarity);
                    }
                }
            }
        }
    }
}

fn extract_file_path(event: &crate::events::Event) -> Option<String> {
    use crate::events::Event::*;
    match event {
        CreateFile { path, .. } => Some(path.to_string_lossy().into_owned()),
        DeleteFile { path } => Some(path.to_string_lossy().into_owned()),
        RenameFile { from, to: _, .. } => Some(from.to_string_lossy().into_owned()),
        MoveFile { from, to: _, .. } => Some(from.to_string_lossy().into_owned()),
        ModifyChunk { path, .. } => Some(path.to_string_lossy().into_owned()),
        _ => None,
    }
}

fn normalize_path(path: &str) -> String {
    path.replace('\\', "/")
}

fn get_parent_directory(path: &str) -> String {
    let path = normalize_path(path);
    if let Some(index) = path.rfind('/') {
        path[..index].to_string()
    } else {
        path
    }
}
