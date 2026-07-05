use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::fs;
use serde::{Deserialize, Serialize};
use crate::events::EventId;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchRef {
    pub name: String,
    pub tip_event_id: Option<EventId>,
    pub created_at: i64,
    pub parent_branch: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchManager {
    branches: HashMap<String, BranchRef>,
    current_branch: String,
    refs_dir: PathBuf,
}

impl BranchManager {
    pub fn open(project_root: &Path) -> Self {
        let refs_dir = project_root.join(".chrononaut").join("refs");
        fs::create_dir_all(&refs_dir).expect("Failed to create refs directory");

        let mut branches = HashMap::new();
        let current_branch = Self::read_current_branch(&refs_dir).unwrap_or_else(|| "main".to_string());

        if let Ok(entries) = fs::read_dir(&refs_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.file_name().and_then(|n| n.to_str()) == Some("HEAD") {
                    continue;
                }
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    let name = name.to_string();
                    if let Ok(content) = fs::read_to_string(&path) {
                        if let Ok(tip) = content.trim().parse::<i64>() {
                            branches.insert(name.clone(), BranchRef {
                                name,
                                tip_event_id: Some(tip),
                                created_at: chrono_now(),
                                parent_branch: None,
                            });
                        }
                    }
                }
            }
        }

        if !branches.contains_key("main") {
            branches.insert("main".to_string(), BranchRef {
                name: "main".to_string(),
                tip_event_id: None,
                created_at: chrono_now(),
                parent_branch: None,
            });
            Self::write_branch_ref(&refs_dir, "main", None);
        }

        Self {
            branches,
            current_branch,
            refs_dir,
        }
    }

    pub fn current_branch(&self) -> &str {
        &self.current_branch
    }

    pub fn list_branches(&self) -> Vec<&BranchRef> {
        self.branches.values().collect()
    }

    pub fn get_branch(&self, name: &str) -> Option<&BranchRef> {
        self.branches.get(name)
    }

    pub fn create_branch(&mut self, name: &str, from_event_id: Option<EventId>) -> Result<(), String> {
        if self.branches.contains_key(name) {
            return Err(format!("Branch '{}' already exists", name));
        }

        let tip = from_event_id.or_else(|| {
            self.branches.get(&self.current_branch)
                .and_then(|b| b.tip_event_id)
        });

        let branch = BranchRef {
            name: name.to_string(),
            tip_event_id: tip,
            created_at: chrono_now(),
            parent_branch: Some(self.current_branch.clone()),
        };

        Self::write_branch_ref(&self.refs_dir, name, tip);
        self.branches.insert(name.to_string(), branch);
        Ok(())
    }

    pub fn delete_branch(&mut self, name: &str) -> Result<(), String> {
        if name == "main" {
            return Err("Cannot delete main branch".to_string());
        }
        if name == self.current_branch {
            return Err("Cannot delete current branch".to_string());
        }

        if self.branches.remove(name).is_some() {
            let path = self.refs_dir.join(name);
            let _ = fs::remove_file(path);
            Ok(())
        } else {
            Err(format!("Branch '{}' not found", name))
        }
    }

    pub fn checkout(&mut self, name: &str) -> Result<(), String> {
        if !self.branches.contains_key(name) {
            return Err(format!("Branch '{}' not found", name));
        }

        self.current_branch = name.to_string();
        Self::write_current_branch(&self.refs_dir, name);
        Ok(())
    }

    pub fn update_tip(&mut self, name: &str, event_id: EventId) -> Result<(), String> {
        if let Some(branch) = self.branches.get_mut(name) {
            branch.tip_event_id = Some(event_id);
            Self::write_branch_ref(&self.refs_dir, name, Some(event_id));
            Ok(())
        } else {
            Err(format!("Branch '{}' not found", name))
        }
    }

    pub fn merge(&self, from_branch: &str, strategy: MergeStrategy) -> Result<MergeResult, String> {
        let from = self.branches.get(from_branch)
            .ok_or_else(|| format!("Branch '{}' not found", from_branch))?;
        let into = self.branches.get(&self.current_branch)
            .ok_or_else(|| format!("Current branch '{}' not found", self.current_branch))?;

        let from_tip = from.tip_event_id.unwrap_or(0);
        let into_tip = into.tip_event_id.unwrap_or(0);

        if from_tip == into_tip {
            return Ok(MergeResult::AlreadyMerged);
        }

        if from_tip == 0 {
            return Ok(MergeResult::NothingToMerge);
        }

        Ok(MergeResult::Merged {
            from: from_branch.to_string(),
            into: self.current_branch.clone(),
            strategy,
            from_event_id: from_tip,
            into_event_id: into_tip,
        })
    }

    fn read_current_branch(refs_dir: &Path) -> Option<String> {
        let head_path = refs_dir.join("HEAD");
        fs::read_to_string(head_path).ok().map(|s| s.trim().to_string())
    }

    fn write_current_branch(refs_dir: &Path, name: &str) {
        let head_path = refs_dir.join("HEAD");
        let _ = fs::write(head_path, name);
    }

    fn write_branch_ref(refs_dir: &Path, name: &str, event_id: Option<EventId>) {
        let path = refs_dir.join(name);
        let content = event_id.map(|id| id.to_string()).unwrap_or_default();
        let _ = fs::write(path, content);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MergeStrategy {
    Theirs,
    Ours,
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MergeResult {
    AlreadyMerged,
    NothingToMerge,
    Merged {
        from: String,
        into: String,
        strategy: MergeStrategy,
        from_event_id: EventId,
        into_event_id: EventId,
    },
    Conflict {
        from: String,
        into: String,
        conflicting_files: Vec<PathBuf>,
    },
}

fn chrono_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}
