use crate::cluster::signals::Signal;
use crate::cluster::graph::SimilarityGraph;
use crate::events::{Event, EventRecord};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub struct SimilaritySignal {
    pub min_similarity: f64,
}

impl SimilaritySignal {
    pub fn new() -> Self {
        Self {
            min_similarity: 0.3,
        }
    }

    fn compute_tf(content: &str) -> HashMap<String, f64> {
        let mut tf = HashMap::new();
        let words: Vec<&str> = content.split_whitespace().collect();
        let total = words.len() as f64;
        if total == 0.0 {
            return tf;
        }
        for word in words {
            *tf.entry(word.to_string()).or_insert(0.0) += 1.0 / total;
        }
        tf
    }

    fn cosine_similarity(a: &HashMap<String, f64>, b: &HashMap<String, f64>) -> f64 {
        let mut dot = 0.0;
        let mut mag_a = 0.0;
        let mut mag_b = 0.0;
        let all_words: HashSet<&String> = a.keys().chain(b.keys()).collect();
        for word in all_words {
            let val_a = a.get(word).copied().unwrap_or(0.0);
            let val_b = b.get(word).copied().unwrap_or(0.0);
            dot += val_a * val_b;
            mag_a += val_a * val_a;
            mag_b += val_b * val_b;
        }
        let denom = mag_a.sqrt() * mag_b.sqrt();
        if denom == 0.0 { 0.0 } else { dot / denom }
    }

    fn extract_path(event: &Event) -> Option<PathBuf> {
        match event {
            Event::CreateFile { path, .. } => Some(path.clone()),
            Event::DeleteFile { path } => Some(path.clone()),
            Event::RenameFile { from, .. } => Some(from.clone()),
            Event::MoveFile { from, .. } => Some(from.clone()),
            Event::ModifyChunk { path, .. } => Some(path.clone()),
            Event::MoveFunction { from_file, .. } => Some(from_file.clone()),
            _ => None,
        }
    }
}

impl Signal for SimilaritySignal {
    fn calculate(&self, graph: &mut SimilarityGraph, events: &[EventRecord]) {
        let mut file_tfs: HashMap<PathBuf, HashMap<String, f64>> = HashMap::new();

        for event in events {
            if let Some(path) = Self::extract_path(&event.event) {
                if let Ok(content) = std::fs::read_to_string(&path) {
                    let tf = Self::compute_tf(&content);
                    file_tfs.insert(path, tf);
                }
            }
        }

        let file_paths: Vec<PathBuf> = file_tfs.keys().cloned().collect();
        for i in 0..file_paths.len() {
            for j in (i + 1)..file_paths.len() {
                let tf_i = &file_tfs[&file_paths[i]];
                let tf_j = &file_tfs[&file_paths[j]];
                let similarity = Self::cosine_similarity(tf_i, tf_j);

                if similarity >= self.min_similarity {
                    let events_i: Vec<i64> = events.iter()
                        .filter(|e| Self::extract_path(&e.event) == Some(file_paths[i].clone()))
                        .map(|e| e.id)
                        .collect();
                    let events_j: Vec<i64> = events.iter()
                        .filter(|e| Self::extract_path(&e.event) == Some(file_paths[j].clone()))
                        .map(|e| e.id)
                        .collect();

                    for &eid_i in &events_i {
                        for &eid_j in &events_j {
                            if eid_i != eid_j {
                                graph.add_edge(eid_i, eid_j, similarity);
                            }
                        }
                    }
                }
            }
        }
    }
}
