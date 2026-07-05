use crate::cluster::signals::Signal;
use crate::cluster::graph::SimilarityGraph;
use crate::events::{Event, EventRecord};
use std::path::PathBuf;

pub struct RenameSignal {
    pub content_similarity_threshold: f64,
    pub path_similarity_threshold: f64,
}

impl RenameSignal {
    pub fn new() -> Self {
        Self {
            content_similarity_threshold: 0.9,
            path_similarity_threshold: 0.7,
        }
    }

    fn compute_content_similarity(a: &[u8], b: &[u8], lang_a: &str, lang_b: &str) -> f64 {
        if a.is_empty() && b.is_empty() {
            return 1.0;
        }
        if a.is_empty() || b.is_empty() {
            return 0.0;
        }

        let hash_a = blake3::hash(a);
        let hash_b = blake3::hash(b);
        let bytes_a = hash_a.as_bytes();
        let bytes_b = hash_b.as_bytes();

        let mut matching = 0;
        for i in 0..32 {
            if bytes_a[i] == bytes_b[i] {
                matching += 1;
            }
        }
        let mut similarity = matching as f64 / 32.0;

        if lang_a == lang_b && lang_a != "unknown" {
            similarity *= 1.1;
        }

        similarity.min(1.0)
    }

    fn compute_path_similarity(a: &PathBuf, b: &PathBuf) -> f64 {
        let a_str = a.to_string_lossy().replace('\\', "/");
        let b_str = b.to_string_lossy().replace('\\', "/");

        let a_parts: Vec<&str> = a_str.split('/').collect();
        let b_parts: Vec<&str> = b_str.split('/').collect();

        if a_parts.is_empty() && b_parts.is_empty() {
            return 1.0;
        }
        if a_parts.is_empty() || b_parts.is_empty() {
            return 0.0;
        }

        let a_name = a_parts.last().unwrap();
        let b_name = b_parts.last().unwrap();

        if a_name == b_name {
            let a_dirs = &a_parts[..a_parts.len() - 1];
            let b_dirs = &b_parts[..b_parts.len() - 1];
            let dir_sim = Self::dir_similarity(a_dirs, b_dirs);
            return 0.7 * 1.0 + 0.3 * dir_sim;
        }

        let name_sim = Self::string_similarity(a_name, b_name);
        let dir_sim = Self::dir_similarity(&a_parts[..a_parts.len().saturating_sub(1)], &b_parts[..b_parts.len().saturating_sub(1)]);
        0.7 * name_sim + 0.3 * dir_sim
    }

    fn dir_similarity(a: &[&str], b: &[&str]) -> f64 {
        if a.is_empty() && b.is_empty() {
            return 1.0;
        }
        if a.is_empty() || b.is_empty() {
            return 0.0;
        }
        let set_a: std::collections::HashSet<&str> = a.iter().cloned().collect();
        let set_b: std::collections::HashSet<&str> = b.iter().cloned().collect();
        let intersection = set_a.intersection(&set_b).count() as f64;
        let union = set_a.union(&set_b).count() as f64;
        if union == 0.0 { 0.0 } else { intersection / union }
    }

    fn string_similarity(a: &str, b: &str) -> f64 {
        if a == b {
            return 1.0;
        }
        let a_lower = a.to_lowercase();
        let b_lower = b.to_lowercase();
        let a_chars: Vec<char> = a_lower.chars().collect();
        let b_chars: Vec<char> = b_lower.chars().collect();

        let mut matches = 0;
        let max_len = a_chars.len().max(b_chars.len());
        let min_len = a_chars.len().min(b_chars.len());
        for i in 0..min_len {
            if a_chars[i] == b_chars[i] {
                matches += 1;
            }
        }
        if max_len == 0 { 0.0 } else { matches as f64 / max_len as f64 }
    }

    fn detect_language(path: &PathBuf) -> &str {
        match path.extension().and_then(|e| e.to_str()) {
            Some("rs") => "rust",
            Some("py") => "python",
            Some("js") | Some("jsx") => "javascript",
            Some("ts") | Some("tsx") => "typescript",
            Some("go") => "go",
            Some("java") => "java",
            _ => "unknown",
        }
    }
}

impl Signal for RenameSignal {
    fn calculate(&self, graph: &mut SimilarityGraph, events: &[EventRecord]) {
        let mut creates: Vec<(&EventRecord, PathBuf, Vec<u8>, &str)> = Vec::new();
        let mut deletes: Vec<(&EventRecord, PathBuf, Vec<u8>, &str)> = Vec::new();

        for event in events {
            match &event.event {
                Event::CreateFile { path, .. } => {
                    if let Ok(content) = std::fs::read(path) {
                        let lang = Self::detect_language(path);
                        creates.push((event, path.clone(), content, lang));
                    }
                }
                Event::DeleteFile { path } => {
                    if let Ok(content) = std::fs::read(path) {
                        let lang = Self::detect_language(path);
                        deletes.push((event, path.clone(), content, lang));
                    }
                }
                _ => {}
            }
        }

        for (del_event, del_path, del_content, del_lang) in &deletes {
            for (create_event, create_path, create_content, create_lang) in &creates {
                let content_sim = Self::compute_content_similarity(del_content, create_content, del_lang, create_lang);
                let path_sim = Self::compute_path_similarity(del_path, create_path);

                if content_sim >= self.content_similarity_threshold
                    || path_sim >= self.path_similarity_threshold
                {
                    let combined = 0.6 * content_sim + 0.4 * path_sim;
                    graph.add_edge(del_event.id, create_event.id, combined);
                }
            }
        }

        for i in 0..creates.len() {
            for j in (i + 1)..creates.len() {
                let (_, path_i, content_i, lang_i) = &creates[i];
                let (_, path_j, content_j, lang_j) = &creates[j];

                let content_sim = Self::compute_content_similarity(content_i, content_j, lang_i, lang_j);
                let path_sim = Self::compute_path_similarity(path_i, path_j);

                if content_sim >= self.content_similarity_threshold
                    && path_sim >= self.path_similarity_threshold
                {
                    let combined = 0.6 * content_sim + 0.4 * path_sim;
                    graph.add_edge(creates[i].0.id, creates[j].0.id, combined);
                }
            }
        }
    }
}
