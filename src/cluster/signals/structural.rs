use crate::cluster::signals::Signal;
use crate::cluster::graph::SimilarityGraph;
use crate::events::{Event, EventRecord};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub struct StructuralSignal {}

impl StructuralSignal {
    pub fn new() -> Self {
        Self {}
    }

    fn compute_structural_hash(content: &str, language: &str) -> Vec<String> {
        let mut signatures = Vec::new();
        for line in content.lines() {
            let trimmed = line.trim();
            match language {
                "rust" => {
                    if trimmed.starts_with("fn ") || trimmed.starts_with("pub fn ") {
                        if let Some(name) = trimmed.split_whitespace().nth(1) {
                            let name = name.split('(').next().unwrap_or(name);
                            let depth = line.len() - line.trim_start().len();
                            signatures.push(format!("fn:{}:{}", name, depth));
                        }
                    } else if trimmed.starts_with("struct ") || trimmed.starts_with("pub struct ") {
                        signatures.push(format!("struct:{}", blake3::hash(trimmed.as_bytes())));
                    } else if trimmed.starts_with("enum ") || trimmed.starts_with("pub enum ") {
                        signatures.push(format!("enum:{}", blake3::hash(trimmed.as_bytes())));
                    } else if trimmed.starts_with("impl ") {
                        signatures.push(format!("impl:{}", blake3::hash(trimmed.as_bytes())));
                    } else if trimmed.starts_with("trait ") || trimmed.starts_with("pub trait ") {
                        signatures.push(format!("trait:{}", blake3::hash(trimmed.as_bytes())));
                    } else if trimmed.starts_with("use ") {
                        signatures.push(format!("import:{}", blake3::hash(trimmed.as_bytes())));
                    } else if trimmed.starts_with("mod ") {
                        signatures.push(format!("module:{}", blake3::hash(trimmed.as_bytes())));
                    }
                }
                "python" => {
                    if trimmed.starts_with("def ") {
                        if let Some(name) = trimmed.split_whitespace().nth(1) {
                            let name = name.split('(').next().unwrap_or(name);
                            signatures.push(format!("fn:{}", name));
                        }
                    } else if trimmed.starts_with("class ") {
                        if let Some(name) = trimmed.split_whitespace().nth(1) {
                            let name = name.split('(').next().unwrap_or(name).split(':').next().unwrap_or(name);
                            signatures.push(format!("class:{}", name));
                        }
                    } else if trimmed.starts_with("import ") || trimmed.starts_with("from ") {
                        signatures.push(format!("import:{}", blake3::hash(trimmed.as_bytes())));
                    }
                }
                "javascript" | "typescript" => {
                    if trimmed.starts_with("function ") || trimmed.starts_with("const ") || trimmed.starts_with("export function") {
                        if let Some(name) = trimmed.split_whitespace().nth(1) {
                            let name = name.split('(').next().unwrap_or(name).split('=').next().unwrap_or(name);
                            signatures.push(format!("fn:{}", name));
                        }
                    } else if trimmed.starts_with("class ") {
                        if let Some(name) = trimmed.split_whitespace().nth(1) {
                            let name = name.split('{').next().unwrap_or(name);
                            signatures.push(format!("class:{}", name));
                        }
                    } else if trimmed.starts_with("import ") || trimmed.starts_with("const ") && trimmed.contains("require(") {
                        signatures.push(format!("import:{}", blake3::hash(trimmed.as_bytes())));
                    }
                }
                "go" => {
                    if trimmed.starts_with("func ") {
                        if let Some(name) = trimmed.split_whitespace().nth(1) {
                            let name = name.split('(').next().unwrap_or(name);
                            signatures.push(format!("fn:{}", name));
                        }
                    } else if trimmed.starts_with("type ") && trimmed.contains("struct") {
                        signatures.push(format!("struct:{}", blake3::hash(trimmed.as_bytes())));
                    } else if trimmed.starts_with("package ") {
                        signatures.push(format!("package:{}", blake3::hash(trimmed.as_bytes())));
                    } else if trimmed.starts_with("import ") {
                        signatures.push(format!("import:{}", blake3::hash(trimmed.as_bytes())));
                    }
                }
                _ => {}
            }
        }
        signatures
    }

    fn detect_language(path: &PathBuf) -> &str {
        match path.extension().and_then(|e| e.to_str()) {
            Some("rs") => "rust",
            Some("py") => "python",
            Some("js") | Some("jsx") => "javascript",
            Some("ts") | Some("tsx") => "typescript",
            Some("go") => "go",
            _ => "unknown",
        }
    }

    fn jaccard_similarity(a: &[String], b: &[String]) -> f64 {
        if a.is_empty() && b.is_empty() {
            return 0.0;
        }
        let set_a: HashSet<&String> = a.iter().collect();
        let set_b: HashSet<&String> = b.iter().collect();
        let intersection = set_a.intersection(&set_b).count() as f64;
        let union = set_a.union(&set_b).count() as f64;
        if union == 0.0 { 0.0 } else { intersection / union }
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

impl Signal for StructuralSignal {
    fn calculate(&self, graph: &mut SimilarityGraph, events: &[EventRecord]) {
        let mut file_hashes: HashMap<PathBuf, Vec<String>> = HashMap::new();

        for event in events {
            if let Some(path) = Self::extract_path(&event.event) {
                if let Ok(content) = std::fs::read_to_string(&path) {
                    let lang = Self::detect_language(&path);
                    let signatures = Self::compute_structural_hash(&content, lang);
                    file_hashes.insert(path, signatures);
                }
            }
        }

        let file_paths: Vec<PathBuf> = file_hashes.keys().cloned().collect();
        for i in 0..file_paths.len() {
            for j in (i + 1)..file_paths.len() {
                let sigs_i = &file_hashes[&file_paths[i]];
                let sigs_j = &file_hashes[&file_paths[j]];
                let similarity = Self::jaccard_similarity(sigs_i, sigs_j);

                if similarity > 0.3 {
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
