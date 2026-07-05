use crate::cluster::signals::Signal;
use crate::cluster::graph::SimilarityGraph;
use crate::events::{Event, EventRecord};
use std::collections::HashMap;
use std::path::PathBuf;

pub struct SymbolSignal {
    pub symbol_weights: SymbolWeights,
}

pub struct SymbolWeights {
    pub function_move: f64,
    pub class_move: f64,
    pub type_move: f64,
    pub module_move: f64,
}

impl Default for SymbolWeights {
    fn default() -> Self {
        Self {
            function_move: 1.0,
            class_move: 0.9,
            type_move: 0.8,
            module_move: 0.7,
        }
    }
}

impl SymbolSignal {
    pub fn new() -> Self {
        Self {
            symbol_weights: SymbolWeights::default(),
        }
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

    fn extract_symbols_rust(content: &str) -> Vec<(String, String)> {
        let mut symbols = Vec::new();
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("fn ") || trimmed.starts_with("pub fn ") {
                if let Some(name) = trimmed.split_whitespace().nth(1) {
                    let name = name.split('(').next().unwrap_or(name);
                    symbols.push(("function".to_string(), name.to_string()));
                }
            } else if trimmed.starts_with("struct ") || trimmed.starts_with("pub struct ") {
                if let Some(name) = trimmed.split_whitespace().nth(1) {
                    let name = name.split('<').next().unwrap_or(name);
                    symbols.push(("struct".to_string(), name.to_string()));
                }
            } else if trimmed.starts_with("enum ") || trimmed.starts_with("pub enum ") {
                if let Some(name) = trimmed.split_whitespace().nth(1) {
                    symbols.push(("enum".to_string(), name.to_string()));
                }
            } else if trimmed.starts_with("trait ") || trimmed.starts_with("pub trait ") {
                if let Some(name) = trimmed.split_whitespace().nth(1) {
                    symbols.push(("trait".to_string(), name.to_string()));
                }
            } else if trimmed.starts_with("impl ") {
                if let Some(name) = trimmed.split_whitespace().nth(1) {
                    let name = name.split('<').next().unwrap_or(name);
                    symbols.push(("impl".to_string(), name.to_string()));
                }
            }
        }
        symbols
    }

    fn extract_symbols_python(content: &str) -> Vec<(String, String)> {
        let mut symbols = Vec::new();
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("def ") {
                if let Some(name) = trimmed.split_whitespace().nth(1) {
                    let name = name.split('(').next().unwrap_or(name);
                    symbols.push(("function".to_string(), name.to_string()));
                }
            } else if trimmed.starts_with("class ") {
                if let Some(name) = trimmed.split_whitespace().nth(1) {
                    let name = name.split('(').next().unwrap_or(name).split(':').next().unwrap_or(name);
                    symbols.push(("class".to_string(), name.to_string()));
                }
            }
        }
        symbols
    }

    fn extract_symbols(content: &str, language: &str) -> Vec<(String, String)> {
        match language {
            "rust" => Self::extract_symbols_rust(content),
            "python" => Self::extract_symbols_python(content),
            _ => Vec::new(),
        }
    }

    fn get_symbol_weight(&self, symbol_type: &str) -> f64 {
        match symbol_type {
            "function" => self.symbol_weights.function_move,
            "struct" | "class" => self.symbol_weights.class_move,
            "enum" => self.symbol_weights.type_move,
            "trait" | "impl" => self.symbol_weights.module_move,
            _ => 0.5,
        }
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

impl Signal for SymbolSignal {
    fn calculate(&self, graph: &mut SimilarityGraph, events: &[EventRecord]) {
        let mut file_symbols: HashMap<PathBuf, Vec<(String, String)>> = HashMap::new();

        for event in events {
            if let Some(path) = Self::extract_path(&event.event) {
                let lang = Self::detect_language(&path);
                if let Ok(content) = std::fs::read_to_string(&path) {
                    let symbols = Self::extract_symbols(&content, lang);
                    file_symbols.insert(path, symbols);
                }
            }
        }

        let mut symbol_to_files: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for (path, symbols) in &file_symbols {
            for (_, name) in symbols {
                symbol_to_files.entry(name.clone()).or_default().push(path.clone());
            }
        }

        for event in events {
            if let Event::MoveFunction {
                from_file: _, to_file, function_name: _, ..
            } = &event.event
            {
                let weight = self.get_symbol_weight("function");
                let to_events: Vec<i64> = events.iter()
                    .filter(|e| Self::extract_path(&e.event) == Some(to_file.clone()) && e.id != event.id)
                    .map(|e| e.id)
                    .collect();
                for &to_eid in &to_events {
                    graph.add_edge(event.id, to_eid, weight);
                }
            }
        }

        for (_symbol_name, files) in &symbol_to_files {
            if files.len() >= 2 {
                for i in 0..files.len() {
                    for j in (i + 1)..files.len() {
                        let events_i: Vec<i64> = events.iter()
                            .filter(|e| Self::extract_path(&e.event) == Some(files[i].clone()))
                            .map(|e| e.id)
                            .collect();
                        let events_j: Vec<i64> = events.iter()
                            .filter(|e| Self::extract_path(&e.event) == Some(files[j].clone()))
                            .map(|e| e.id)
                            .collect();

                        for &eid_i in &events_i {
                            for &eid_j in &events_j {
                                if eid_i != eid_j {
                                    let weight = self.get_symbol_weight("function");
                                    graph.add_edge(eid_i, eid_j, weight * 0.5);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
