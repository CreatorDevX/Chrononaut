use crate::cluster::signals::Signal;
use crate::cluster::graph::SimilarityGraph;
use crate::events::{Event, EventRecord};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub struct DependencySignal {}

impl DependencySignal {
    pub fn new() -> Self {
        Self {}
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

    fn detect_language(path: &PathBuf) -> Option<&str> {
        match path.extension().and_then(|e| e.to_str()) {
            Some("rs") => Some("rust"),
            Some("py") => Some("python"),
            Some("js") => Some("javascript"),
            Some("ts") | Some("tsx") => Some("typescript"),
            Some("go") => Some("go"),
            Some("java") => Some("java"),
            _ => None,
        }
    }

    fn extract_imports_rust(content: &str) -> HashSet<String> {
        let mut imports = HashSet::new();
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("use ") {
                let import = trimmed.trim_start_matches("use ").trim_end_matches(';').trim();
                if let Some(base) = import.split("::").next() {
                    imports.insert(base.to_string());
                }
            } else if trimmed.starts_with("mod ") {
                let mod_name = trimmed.trim_start_matches("mod ").trim_end_matches('{').trim().trim_end_matches(';').trim();
                imports.insert(mod_name.to_string());
            }
        }
        imports
    }

    fn extract_imports_python(content: &str) -> HashSet<String> {
        let mut imports = HashSet::new();
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("import ") {
                let module = trimmed.trim_start_matches("import ").split_whitespace().next().unwrap_or("");
                if let Some(base) = module.split('.').next() {
                    imports.insert(base.to_string());
                }
            } else if trimmed.starts_with("from ") {
                if let Some(module) = trimmed.split_whitespace().nth(1) {
                    if let Some(base) = module.split('.').next() {
                        imports.insert(base.to_string());
                    }
                }
            }
        }
        imports
    }

    fn extract_imports_javascript(content: &str) -> HashSet<String> {
        let mut imports = HashSet::new();
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("import ") {
                if let Some(from_pos) = trimmed.rfind(" from ") {
                    let module_part = trimmed[from_pos + 6..].trim().trim_matches('\'').trim_matches('"');
                    if let Some(base) = module_part.split('/').last() {
                        imports.insert(base.to_string());
                    }
                }
            } else if trimmed.starts_with("require(") {
                if let Some(start) = trimmed.find('(') {
                    if let Some(end) = trimmed.find(')') {
                        let module = trimmed[start + 1..end].trim_matches('\'').trim_matches('"');
                        if let Some(base) = module.split('/').last() {
                            imports.insert(base.to_string());
                        }
                    }
                }
            }
        }
        imports
    }

    fn extract_imports(content: &str, language: &str) -> HashSet<String> {
        match language {
            "rust" => Self::extract_imports_rust(content),
            "python" => Self::extract_imports_python(content),
            "javascript" | "typescript" => Self::extract_imports_javascript(content),
            _ => HashSet::new(),
        }
    }

    fn find_related_files(project_root: &PathBuf, module_name: &str) -> Vec<PathBuf> {
        let mut related = Vec::new();
        if let Ok(entries) = std::fs::read_dir(project_root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    if stem == module_name || stem.starts_with(&format!("{}.", module_name)) {
                        related.push(path);
                    }
                }
            }
        }
        related
    }
}

impl Signal for DependencySignal {
    fn calculate(&self, graph: &mut SimilarityGraph, events: &[EventRecord]) {
        let mut file_imports: HashMap<PathBuf, HashSet<String>> = HashMap::new();

        for event in events {
            if let Some(path) = Self::extract_path(&event.event) {
                if let Some(lang) = Self::detect_language(&path) {
                    if let Ok(content) = std::fs::read_to_string(&path) {
                        let imports = Self::extract_imports(&content, lang);
                        file_imports.insert(path, imports);
                    }
                }
            }
        }

        let project_root = std::env::current_dir().unwrap_or_default();
        let mut file_to_events: HashMap<PathBuf, Vec<i64>> = HashMap::new();
        for event in events {
            if let Some(path) = Self::extract_path(&event.event) {
                file_to_events.entry(path).or_default().push(event.id);
            }
        }

        for (file, imports) in &file_imports {
            for import_module in imports {
                let related_files = Self::find_related_files(&project_root, import_module);
                for related in related_files {
                    if let Some(related_events) = file_to_events.get(&related) {
                        if let Some(file_events) = file_to_events.get(file) {
                            for &eid_from in file_events {
                                for &eid_to in related_events {
                                    if eid_from != eid_to {
                                        graph.add_edge(eid_from, eid_to, 0.8);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
