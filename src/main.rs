mod events;
mod storage;
mod chunker;
mod watcher;
mod cli;
mod git;
mod branch;
mod cluster;
mod daemon;
mod projection;

use clap::Parser;
use cli::{Cli, Commands};
use std::path::Path;

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Commands::Init => {
            init_chrononaut();
        }
        Commands::Watch => {
            watch_directory();
        }
        Commands::Events { since, r#type, file } => {
            show_events(since, r#type, file);
        }
        Commands::Snapshot { at } => {
            show_snapshot(at);
        }
        Commands::Diff { at1, at2 } => {
            show_diff(at1, at2);
        }
        Commands::Suggest { since, resolution, min_size } => {
            suggest_clusters(since, resolution, min_size);
        }
        Commands::Commit { events, message } => {
            commit_events(events, message);
        }
        Commands::Checkout { file, at } => {
            checkout_file(file, at);
        }
        Commands::ImportGit { range } => {
            import_git(range);
        }
        Commands::ExportGit { events } => {
            export_git(events);
        }
        Commands::Branch { name, delete } => {
            handle_branch(name, delete);
        }
        Commands::Merge { branch, strategy } => {
            merge_branch(branch, strategy);
        }
        Commands::Push => {
            push_to_git();
        }
        Commands::Stats => {
            show_stats();
        }
        Commands::Gc => {
            garbage_collect();
        }
    }
}

fn init_chrononaut() {
    let chrononaut_dir = Path::new(".chrononaut");
    std::fs::create_dir_all(chrononaut_dir).expect("Failed to create .chrononaut directory");

    let chunks_dir = chrononaut_dir.join("chunks");
    std::fs::create_dir_all(&chunks_dir).expect("Failed to create chunks directory");

    let refs_dir = chrononaut_dir.join("refs");
    std::fs::create_dir_all(&refs_dir).expect("Failed to create refs directory");

    let events_db = chrononaut_dir.join("stream.db");
    let _store = events::EventStore::open(&events_db).expect("Failed to create event store");

    let head_path = refs_dir.join("HEAD");
    if !head_path.exists() {
        std::fs::write(&head_path, "main").expect("Failed to create HEAD");
    }

    let main_ref = refs_dir.join("main");
    if !main_ref.exists() {
        std::fs::write(&main_ref, "").expect("Failed to create main ref");
    }

    println!("Chrononaut initialized in current directory");
}

fn watch_directory() {
    let root = std::env::current_dir().expect("Failed to get current directory");
    let mut daemon = daemon::service::Daemon::new(&root);
    daemon.run();
}

fn show_events(since: Option<String>, _type: Option<String>, _file: Option<String>) {
    let chrononaut_dir = Path::new(".chrononaut");
    if !chrononaut_dir.exists() {
        eprintln!("Chrononaut not initialized. Run 'chrononaut init' first.");
        return;
    }

    let events_db = chrononaut_dir.join("stream.db");
    let store = events::EventStore::open(&events_db).expect("Failed to open event store");

    let since_timestamp = since.map(parse_duration);
    let events = store.list_events(None, since_timestamp, Some(100)).expect("Failed to list events");

    println!("Recent events:");
    for event in &events {
        println!("  [{}] {:?}", event.id, event.event);
    }
}

fn show_snapshot(at: Option<String>) {
    let chrononaut_dir = Path::new(".chrononaut");
    if !chrononaut_dir.exists() {
        eprintln!("Chrononaut not initialized. Run 'chrononaut init' first.");
        return;
    }

    let events_db = chrononaut_dir.join("stream.db");
    let store = events::EventStore::open(&events_db).expect("Failed to open event store");

    let since_timestamp = at.map(parse_duration);
    let events = store.list_events(None, since_timestamp, Some(10000)).expect("Failed to list events");

    let snapshot = projection::Snapshot::from_events(&events);

    println!("Snapshot at: {}", format_timestamp(snapshot.timestamp));
    println!("Event ID: {}", snapshot.event_id);
    println!("Files: {}", snapshot.file_count());
    println!("Total size: {} bytes", snapshot.total_size());
    println!();
    println!("Files:");

    let mut files: Vec<_> = snapshot.list_files();
    files.sort_by(|a, b| a.path.cmp(&b.path));

    for file in files {
        println!("  {} ({} bytes)", file.path.display(), file.size);
    }
}

fn show_diff(at1: Option<String>, at2: Option<String>) {
    let chrononaut_dir = Path::new(".chrononaut");
    if !chrononaut_dir.exists() {
        eprintln!("Chrononaut not initialized. Run 'chrononaut init' first.");
        return;
    }

    let events_db = chrononaut_dir.join("stream.db");
    let store = events::EventStore::open(&events_db).expect("Failed to open event store");

    let ts1 = at1.map(parse_duration);
    let events1 = store.list_events(None, ts1, Some(10000)).expect("Failed to list events");
    let snapshot1 = projection::Snapshot::from_events(&events1);

    let ts2 = at2.map(parse_duration);
    let events2 = store.list_events(None, ts2, Some(10000)).expect("Failed to list events");
    let snapshot2 = projection::Snapshot::from_events(&events2);

    let diff = projection::Diff::between(&snapshot1, &snapshot2);

    if diff.is_empty() {
        println!("No differences found.");
        return;
    }

    println!("Diff: {}", diff.summary());

    if !diff.added.is_empty() {
        println!();
        println!("Added:");
        for entry in &diff.added {
            let hash_str = entry.new_hash.map(|h| hex::encode(h)).unwrap_or_default();
            println!("  + {} ({} bytes, hash: {})", entry.path.display(), entry.new_size.unwrap_or(0), &hash_str[..8]);
        }
    }

    if !diff.modified.is_empty() {
        println!();
        println!("Modified:");
        for entry in &diff.modified {
            let old_hash_str = entry.old_hash.map(|h| hex::encode(h)).unwrap_or_default();
            let new_hash_str = entry.new_hash.map(|h| hex::encode(h)).unwrap_or_default();
            println!("  ~ {} ({} -> {} bytes, {} -> {})",
                entry.path.display(),
                entry.old_size.unwrap_or(0),
                entry.new_size.unwrap_or(0),
                &old_hash_str[..8],
                &new_hash_str[..8],
            );
        }
    }

    if !diff.removed.is_empty() {
        println!();
        println!("Removed:");
        for entry in &diff.removed {
            let hash_str = entry.old_hash.map(|h| hex::encode(h)).unwrap_or_default();
            println!("  - {} (hash: {})", entry.path.display(), &hash_str[..8]);
        }
    }
}

fn suggest_clusters(since: Option<String>, resolution: f64, min_size: usize) {
    let chrononaut_dir = Path::new(".chrononaut");
    if !chrononaut_dir.exists() {
        eprintln!("Chrononaut not initialized. Run 'chrononaut init' first.");
        return;
    }

    let events_db = chrononaut_dir.join("stream.db");
    let store = match events::EventStore::open(&events_db) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to open event store: {}", e);
            return;
        }
    };

    let since_timestamp = since.as_ref().map(|s| parse_duration(s.clone()));
    let events = match store.list_events(None, since_timestamp, Some(100000)) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("Failed to list events: {}", e);
            return;
        }
    };

    if events.is_empty() {
        println!("No events found to cluster.");
        return;
    }

    let mut clusterer = if (resolution - 1.0).abs() < f64::EPSILON {
        cluster::ChangeClusterer::new()
    } else {
        cluster::ChangeClusterer::with_resolution(resolution)
    };
    clusterer.min_cluster_size = min_size;
    clusterer.add_signal(Box::new(cluster::signals::TemporalSignal::new(1800)));
    clusterer.add_signal(Box::new(cluster::signals::DependencySignal::new()));
    clusterer.add_signal(Box::new(cluster::signals::SymbolSignal::new()));
    clusterer.add_signal(Box::new(cluster::signals::CoChangeSignal::new(24, 2)));
    clusterer.add_signal(Box::new(cluster::signals::StructuralSignal::new()));
    clusterer.add_signal(Box::new(cluster::signals::SimilaritySignal::new()));
    clusterer.add_signal(Box::new(cluster::signals::RenameSignal::new()));

    let clusters = clusterer.cluster_events(&events);

    if clusters.is_empty() {
        println!("No meaningful clusters found.");
        return;
    }

    println!("Suggested clusters from events:");
    println!("  Total clusters: {}", clusterer.cluster_count());
    println!();

    for (i, cluster) in clusters.iter().enumerate() {
        let min_ts = cluster.iter()
            .filter_map(|id| events.iter().find(|e| e.id == *id))
            .map(|e| e.timestamp)
            .min()
            .unwrap_or(0);
        let max_ts = cluster.iter()
            .filter_map(|id| events.iter().find(|e| e.id == *id))
            .map(|e| e.timestamp)
            .max()
            .unwrap_or(0);

        let file_count = cluster.iter()
            .filter_map(|id| events.iter().find(|e| e.id == *id))
            .filter_map(|e| extract_path_from_event(&e.event))
            .collect::<std::collections::HashSet<_>>()
            .len();

        let event_ids_str: Vec<String> = cluster.iter().map(|id| id.to_string()).collect();

        println!(
            "  Cluster {}: {} events, {} files ({}) [events: {}]",
            i + 1,
            cluster.len(),
            file_count,
            format_time_range(min_ts, max_ts),
            event_ids_str.join(", "),
        );
    }

    println!();
    println!("To commit a cluster: chrononaut commit <cluster_id> -m \"message\"");
    println!();

    let mut event_cluster_map: Vec<(i64, Option<usize>)> = events.iter()
        .map(|e| (e.id, clusterer.find_cluster_for_event(e.id)))
        .collect();
    event_cluster_map.sort_by_key(|(_, c)| c.unwrap_or(usize::MAX));

    println!("Event -> Cluster mapping:");
    for (event_id, cluster_id) in &event_cluster_map {
        let cluster_str = match cluster_id {
            Some(c) => format!("Cluster {}", c + 1),
            None => "unclustered".to_string(),
        };
        println!("  Event {} -> {}", event_id, cluster_str);
    }
}

fn extract_path_from_event(event: &events::Event) -> Option<String> {
    match event {
        events::Event::CreateFile { path, .. } => Some(path.to_string_lossy().into_owned()),
        events::Event::DeleteFile { path } => Some(path.to_string_lossy().into_owned()),
        events::Event::RenameFile { from, .. } => Some(from.to_string_lossy().into_owned()),
        events::Event::MoveFile { from, .. } => Some(from.to_string_lossy().into_owned()),
        events::Event::ModifyChunk { path, .. } => Some(path.to_string_lossy().into_owned()),
        events::Event::MoveFunction { from_file, .. } => Some(from_file.to_string_lossy().into_owned()),
        _ => None,
    }
}

fn format_time_range(min_ts: i64, max_ts: i64) -> String {
    if min_ts == 0 || max_ts == 0 {
        return "unknown time".to_string();
    }
    let min_secs = min_ts / 1_000_000_000;
    let max_secs = max_ts / 1_000_000_000;

    if min_secs == max_secs {
        format_timestamp(min_ts)
    } else {
        format!("{} - {}", format_timestamp(min_ts), format_timestamp(max_ts))
    }
}

fn commit_events(events: Option<String>, message: String) {
    let chrononaut_dir = Path::new(".chrononaut");
    if !chrononaut_dir.exists() {
        eprintln!("Chrononaut not initialized. Run 'chrononaut init' first.");
        return;
    }

    let root = std::env::current_dir().expect("Failed to get current directory");

    let event_ids: Vec<i64> = match events {
        Some(ref s) => s.split(',').filter_map(|id| id.trim().parse().ok()).collect(),
        None => {
            eprintln!("Please specify event IDs with --events");
            return;
        }
    };

    if event_ids.is_empty() {
        eprintln!("No valid event IDs provided.");
        return;
    }

    let repo = match git2::Repository::open(std::env::current_dir().unwrap()) {
        Ok(r) => r,
        Err(_) => {
            eprintln!("Not a git repository. Initialize git first with 'git init'.");
            return;
        }
    };

    let events_db = chrononaut_dir.join("stream.db");
    let store = events::EventStore::open(&events_db).expect("Failed to open event store");

    let exporter = git::GitExporter::new(&repo);

    match exporter.commit_events(&store, &event_ids, &message, "Chrononaut", "chrononaut@local") {
        Ok(oid) => {
            let mut manager = branch::BranchManager::open(&root);
            if let Some(&last_id) = event_ids.iter().max() {
                let current = manager.current_branch().to_string();
                let _ = manager.update_tip(&current, last_id);
            }
            println!("Created git commit: {}", &oid.to_string()[..8]);
        }
        Err(e) => {
            eprintln!("Failed to create git commit: {}", e);
        }
    }
}

fn checkout_file(file: String, at: Option<String>) {
    let chrononaut_dir = Path::new(".chrononaut");
    if !chrononaut_dir.exists() {
        eprintln!("Chrononaut not initialized. Run 'chrononaut init' first.");
        return;
    }

    let root = std::env::current_dir().expect("Failed to get current directory");
    let target_path = root.join(&file);

    let events_db = chrononaut_dir.join("stream.db");
    let store = events::EventStore::open(&events_db).expect("Failed to open event store");

    let since_timestamp = at.map(parse_duration);
    let events = store.list_events(None, since_timestamp, Some(10000)).expect("Failed to list events");
    let snapshot = projection::Snapshot::from_events(&events);

    match snapshot.get_file(Path::new(&file)) {
        Some(entry) => {
            let chunk_store = storage::chunk_store::ChunkStore::open(&chrononaut_dir);
            match chunk_store.get(&entry.content_hash) {
                Some(content) => {
                    if let Some(parent) = target_path.parent() {
                        std::fs::create_dir_all(parent).ok();
                    }
                    std::fs::write(&target_path, &content).expect("Failed to write file");
                    println!("Restored {} to version from {}", file, format_timestamp(snapshot.timestamp));
                }
                None => {
                    eprintln!("Chunk not found for file. Data may be corrupted.");
                }
            }
        }
        None => {
            eprintln!("File '{}' not found in snapshot.", file);
        }
    }
}

fn handle_branch(name: Option<String>, delete: bool) {
    let chrononaut_dir = Path::new(".chrononaut");
    if !chrononaut_dir.exists() {
        eprintln!("Chrononaut not initialized. Run 'chrononaut init' first.");
        return;
    }

    let root = std::env::current_dir().expect("Failed to get current directory");
    let mut manager = branch::BranchManager::open(&root);

    match name {
        Some(name) => {
            if delete {
                match manager.delete_branch(&name) {
                    Ok(()) => println!("Deleted branch: {}", name),
                    Err(e) => eprintln!("Failed to delete branch: {}", e),
                }
            } else if name.starts_with('-') {
                match manager.create_branch(&name.trim_start_matches('-'), None) {
                    Ok(()) => println!("Created branch: {}", name.trim_start_matches('-')),
                    Err(e) => eprintln!("Failed to create branch: {}", e),
                }
            } else {
                if manager.get_branch(&name).is_some() {
                    match manager.checkout(&name) {
                        Ok(()) => println!("Switched to branch: {}", name),
                        Err(e) => eprintln!("Failed to switch branch: {}", e),
                    }
                } else {
                    match manager.create_branch(&name, None) {
                        Ok(()) => {
                            let _ = manager.checkout(&name);
                            println!("Created and switched to branch: {}", name);
                        }
                        Err(e) => eprintln!("Failed to create branch: {}", e),
                    }
                }
            }
        }
        None => {
            let branches = manager.list_branches();
            let current = manager.current_branch().to_string();
            println!("Branches:");
            for branch in branches {
                let marker = if branch.name == current { "* " } else { "  " };
                let tip = branch.tip_event_id.map(|id| id.to_string()).unwrap_or_else(|| "none".to_string());
                println!("{}{} (tip: {})", marker, branch.name, tip);
            }
        }
    }
}

fn merge_branch(branch_name: String, strategy: String) {
    let chrononaut_dir = Path::new(".chrononaut");
    if !chrononaut_dir.exists() {
        eprintln!("Chrononaut not initialized. Run 'chrononaut init' first.");
        return;
    }

    let root = std::env::current_dir().expect("Failed to get current directory");
    let manager = branch::BranchManager::open(&root);

    let merge_strategy = match strategy.as_str() {
        "theirs" => branch::MergeStrategy::Theirs,
        "manual" => branch::MergeStrategy::Manual,
        _ => branch::MergeStrategy::Ours,
    };

    match manager.merge(&branch_name, merge_strategy) {
        Ok(result) => {
            match result {
                branch::MergeResult::AlreadyMerged => {
                    println!("Branch '{}' is already merged", branch_name);
                }
                branch::MergeResult::NothingToMerge => {
                    println!("Nothing to merge from '{}'", branch_name);
                }
                branch::MergeResult::Merged { from, into, .. } => {
                    println!("Merged '{}' into '{}'", from, into);
                }
                branch::MergeResult::Conflict { from, into, conflicting_files } => {
                    eprintln!("Merge conflict between '{}' and '{}':", from, into);
                    for file in conflicting_files {
                        eprintln!("  {}", file.display());
                    }
                }
            }
        }
        Err(e) => {
            eprintln!("Failed to merge branch: {}", e);
        }
    }
}

fn push_to_git() {
    let chrononaut_dir = Path::new(".chrononaut");
    if !chrononaut_dir.exists() {
        eprintln!("Chrononaut not initialized. Run 'chrononaut init' first.");
        return;
    }

    let repo = match git2::Repository::open(std::env::current_dir().unwrap()) {
        Ok(r) => r,
        Err(_) => {
            eprintln!("Not a git repository. Initialize git first with 'git init'.");
            return;
        }
    };

    let remote_name = "origin";
    let branch_name = "main";

    match repo.find_remote(remote_name) {
        Ok(mut remote) => {
            let mut callbacks = git2::RemoteCallbacks::new();
            callbacks.credentials(|_url, _username, _allowed| {
                git2::Cred::default()
            });

            let mut push_options = git2::PushOptions::new();
            push_options.remote_callbacks(callbacks);

            match remote.push(
                &[&format!("refs/heads/{}", branch_name)],
                Some(&mut push_options),
            ) {
                Ok(()) => {
                    println!("Pushed to {}/{}", remote_name, branch_name);
                }
                Err(e) => {
                    eprintln!("Failed to push: {}", e);
                }
            }
        }
        Err(e) => {
            eprintln!("Remote '{}' not found: {}", remote_name, e);
        }
    }
}

fn import_git(range: Option<String>) {
    let chrononaut_dir = Path::new(".chrononaut");
    if !chrononaut_dir.exists() {
        eprintln!("Chrononaut not initialized. Run 'chrononaut init' first.");
        return;
    }

    let repo = match git2::Repository::open(std::env::current_dir().unwrap()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Failed to open git repository: {}", e);
            return;
        }
    };

    let events_db = chrononaut_dir.join("stream.db");
    let store = events::EventStore::open(&events_db).expect("Failed to open event store");

    let importer = git::GitImporter::new(&repo, &store);

    let result = match range {
        Some(ref r) => {
            let parts: Vec<&str> = r.splitn(2, "..").collect();
            if parts.len() == 2 {
                importer.import_range(parts[0], parts[1])
            } else {
                eprintln!("Invalid range format. Use: from..to");
                return;
            }
        }
        None => importer.import_all(),
    };

    match result {
        Ok(count) => {
            println!("Imported {} git commits into Chrononaut", count);
        }
        Err(e) => {
            eprintln!("Failed to import git history: {}", e);
        }
    }
}

fn export_git(events: Option<String>) {
    let chrononaut_dir = Path::new(".chrononaut");
    if !chrononaut_dir.exists() {
        eprintln!("Chrononaut not initialized. Run 'chrononaut init' first.");
        return;
    }

    let event_ids: Vec<i64> = match events {
        Some(ref s) => s.split(',').filter_map(|id| id.trim().parse().ok()).collect(),
        None => {
            eprintln!("Please specify event IDs with --events");
            return;
        }
    };

    if event_ids.is_empty() {
        eprintln!("No valid event IDs provided.");
        return;
    }

    let repo = match git2::Repository::open(std::env::current_dir().unwrap()) {
        Ok(r) => r,
        Err(_) => {
            eprintln!("Not a git repository. Initialize git first with 'git init'.");
            return;
        }
    };

    let events_db = chrononaut_dir.join("stream.db");
    let store = events::EventStore::open(&events_db).expect("Failed to open event store");

    let exporter = git::GitExporter::new(&repo);

    match exporter.commit_events(&store, &event_ids, "Chrononaut export", "Chrononaut", "chrononaut@local") {
        Ok(oid) => {
            println!("Created git commit: {}", &oid.to_string()[..8]);
        }
        Err(e) => {
            eprintln!("Failed to create git commit: {}", e);
        }
    }
}

fn show_stats() {
    let chrononaut_dir = Path::new(".chrononaut");
    if !chrononaut_dir.exists() {
        eprintln!("Chrononaut not initialized. Run 'chrononaut init' first.");
        return;
    }

    let events_db = chrononaut_dir.join("stream.db");
    let store = events::EventStore::open(&events_db).expect("Failed to open event store");

    let events = store.list_events(None, None, Some(100000)).expect("Failed to list events");

    let mut file_creates = 0u64;
    let mut file_deletes = 0u64;
    let mut file_modifies = 0u64;
    let mut file_renames = 0u64;
    let mut file_moves = 0u64;
    let mut function_moves = 0u64;
    let mut total_bytes = 0u64;

    for event in &events {
        match &event.event {
            events::Event::CreateFile { size, .. } => {
                file_creates += 1;
                total_bytes += size;
            }
            events::Event::DeleteFile { .. } => {
                file_deletes += 1;
            }
            events::Event::ModifyChunk { .. } => {
                file_modifies += 1;
            }
            events::Event::RenameFile { .. } => {
                file_renames += 1;
            }
            events::Event::MoveFile { .. } => {
                file_moves += 1;
            }
            events::Event::MoveFunction { .. } => {
                function_moves += 1;
            }
            _ => {}
        }
    }

    let db_size = std::fs::metadata(&events_db).map(|m| m.len()).unwrap_or(0);

    let chunks_dir = chrononaut_dir.join("chunks");
    let chunks_size = if chunks_dir.exists() {
        std::fs::read_dir(&chunks_dir)
            .map(|entries| {
                entries
                    .filter_map(|e| e.ok())
                    .filter_map(|e| std::fs::metadata(e.path()).ok())
                    .map(|m| m.len())
                    .sum::<u64>()
            })
            .unwrap_or(0)
    } else {
        0
    };

    let refs_dir = chrononaut_dir.join("refs");
    let branches = if refs_dir.exists() {
        std::fs::read_dir(&refs_dir)
            .map(|entries| {
                entries
                    .filter_map(|e| e.ok())
                    .filter(|e| e.file_name().to_string_lossy() != "HEAD")
                    .count()
            })
            .unwrap_or(0)
    } else {
        0
    };

    println!("Chrononaut Statistics");
    println!("  Total events: {}", events.len());
    println!("  File creates: {}", file_creates);
    println!("  File deletes: {}", file_deletes);
    println!("  File modifies: {}", file_modifies);
    println!("  File renames: {}", file_renames);
    println!("  File moves: {}", file_moves);
    println!("  Function moves: {}", function_moves);
    println!("  Total bytes tracked: {}", total_bytes);
    println!("  Database size: {} bytes", db_size);
    println!("  Chunks size: {} bytes", chunks_size);
    println!("  Branches: {}", branches);
}

fn garbage_collect() {
    let chrononaut_dir = Path::new(".chrononaut");
    if !chrononaut_dir.exists() {
        eprintln!("Chrononaut not initialized. Run 'chrononaut init' first.");
        return;
    }

    println!("Starting garbage collection...");

    let events_db = chrononaut_dir.join("stream.db");
    let store = match events::EventStore::open(&events_db) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to open event store: {}", e);
            return;
        }
    };

    let events = store.list_events(None, None, Some(100000)).expect("Failed to list events");

    let mut referenced_hashes = std::collections::HashSet::new();
    for event in &events {
        match &event.event {
            events::Event::CreateFile { content_hash, .. } => {
                referenced_hashes.insert(content_hash.clone());
            }
            events::Event::ModifyChunk { new_hash, .. } => {
                referenced_hashes.insert(new_hash.clone());
            }
            _ => {}
        }
    }

    let chunks_dir = chrononaut_dir.join("chunks");
    if chunks_dir.exists() {
        let mut removed = 0u64;
        let mut kept = 0u64;

        if let Ok(entries) = std::fs::read_dir(&chunks_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if let Ok(sub_entries) = std::fs::read_dir(&path) {
                        for sub_entry in sub_entries.flatten() {
                            let chunk_path = sub_entry.path();
                            if chunk_path.is_file() {
                                if let Some(name) = chunk_path.file_name().and_then(|n| n.to_str()) {
                                    if let Ok(hash_bytes) = hex::decode(name) {
                                        if hash_bytes.len() == 32 {
                                            let mut hash = [0u8; 32];
                                            hash.copy_from_slice(&hash_bytes);
                                            if !referenced_hashes.contains(&hash) {
                                                let _ = std::fs::remove_file(&chunk_path);
                                                removed += 1;
                                            } else {
                                                kept += 1;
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

        println!("Garbage collection complete:");
        println!("  Removed {} unreferenced chunks", removed);
        println!("  Kept {} referenced chunks", kept);
    } else {
        println!("No chunks directory found.");
    }

    let db_size_before = std::fs::metadata(&events_db).map(|m| m.len()).unwrap_or(0);
    println!("  Database size: {} bytes", db_size_before);
}

fn parse_duration(s: String) -> i64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;

    if s.is_empty() {
        return now;
    }

    let last_char = s.chars().last().unwrap();
    let numeric_part: String = s.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();

    let value: f64 = numeric_part.parse().unwrap_or(0.0);

    match last_char {
        's' => now - (value as i64),
        'm' => now - (value as i64 * 60),
        'h' => now - (value as i64 * 3600),
        'd' => now - (value as i64 * 86400),
        _ => now,
    }
}

fn format_timestamp(timestamp: i64) -> String {
    let secs = timestamp / 1000000000;
    let dt = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs as u64);
    let datetime: std::time::SystemTime = dt;
    format!("{:?}", datetime)
}
