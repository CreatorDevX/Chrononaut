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
use std::path::{Path, PathBuf};

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Commands::Init => {
            init_chrononaut();
        }
        Commands::Watch => {
            watch_directory();
        }
        Commands::Scan => {
            scan_filesystem();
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
        Commands::Edit { since, resolution, min_size } => {
            edit_clusters(since, resolution, min_size);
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
        Commands::Pull => {
            pull_from_git();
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

fn edit_clusters(since: Option<String>, resolution: f64, min_size: usize) {
    use console::Term;
    use dialoguer::{Input, Select, MultiSelect};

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

    let initial_clusters = clusterer.cluster_events(&events);

    if initial_clusters.is_empty() {
        println!("No meaningful clusters found.");
        return;
    }

    let mut clusters: Vec<Vec<i64>> = initial_clusters.into_iter().collect();

    let term = Term::stdout();

    loop {
        let _ = term.clear_screen();
        println!("=== Chrononaut Edit Mode ===");
        println!("  {} clusters, {} total events", clusters.len(), events.len());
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
                "  [{}] {} events, {} files ({}) [{}]",
                i + 1,
                cluster.len(),
                file_count,
                format_time_range(min_ts, max_ts),
                event_ids_str.join(", "),
            );
        }

        println!();
        let actions = vec![
            "View cluster details",
            "Move event to another cluster",
            "Merge two clusters",
            "Split cluster (select events to extract)",
            "Create new empty cluster",
            "Delete empty cluster",
            "Commit a cluster",
            "Commit all clusters",
            "Quit without committing",
        ];

        let selection = match Select::new()
            .with_prompt("Action")
            .items(&actions)
            .default(0)
            .interact_opt()
        {
            Ok(Some(s)) => s,
            Ok(None) | Err(_) => return,
        };

        match selection {
            0 => {
                // View cluster details
                let cluster_idx = match Select::new()
                    .with_prompt("Select cluster")
                    .items(&clusters.iter().enumerate().map(|(i, c)| format!("[{}] {} events", i + 1, c.len())).collect::<Vec<_>>())
                    .interact_opt()
                {
                    Ok(Some(s)) => s,
                    Ok(None) | Err(_) => continue,
                };

                let _ = term.clear_screen();
                println!("Cluster {} details:", cluster_idx + 1);
                println!();
                for event_id in &clusters[cluster_idx] {
                    if let Some(record) = events.iter().find(|e| e.id == *event_id) {
                        let path_str = extract_path_from_event(&record.event)
                            .unwrap_or_else(|| "(no path)".to_string());
                        println!("  [{}] {:?} {}", record.id, record.event, path_str);
                    }
                }
                println!();
                println!("Press Enter to continue...");
                let _: String = Input::new().interact_text().unwrap_or_default();
            }
            1 => {
                // Move event to another cluster
                let all_event_ids: Vec<String> = events.iter().map(|e| e.id.to_string()).collect();
                let event_idx = match MultiSelect::new()
                    .with_prompt("Select events to move")
                    .items(&all_event_ids)
                    .interact_opt()
                {
                    Ok(Some(s)) => s,
                    Ok(None) | Err(_) => continue,
                };

                if event_idx.is_empty() {
                    continue;
                }

                let target = match Select::new()
                    .with_prompt("Move to cluster")
                    .items(&clusters.iter().enumerate().map(|(i, c)| format!("[{}] {} events", i + 1, c.len())).collect::<Vec<_>>())
                    .interact_opt()
                {
                    Ok(Some(s)) => s,
                    Ok(None) | Err(_) => continue,
                };

                let event_ids_to_move: Vec<i64> = event_idx.iter().map(|&idx| events[idx].id).collect();

                for event_id in &event_ids_to_move {
                    for cluster in &mut clusters {
                        cluster.retain(|id| id != event_id);
                    }
                    clusters[target].push(*event_id);
                }

                clusters.retain(|c| !c.is_empty());
            }
            2 => {
                // Merge two clusters
                if clusters.len() < 2 {
                    println!("Need at least 2 clusters to merge.");
                    continue;
                }

                let idx1 = match Select::new()
                    .with_prompt("First cluster")
                    .items(&clusters.iter().enumerate().map(|(i, c)| format!("[{}] {} events", i + 1, c.len())).collect::<Vec<_>>())
                    .interact_opt()
                {
                    Ok(Some(s)) => s,
                    Ok(None) | Err(_) => continue,
                };

                let idx2 = match Select::new()
                    .with_prompt("Second cluster")
                    .items(&clusters.iter().enumerate().filter(|(i, _)| *i != idx1).map(|(i, c)| format!("[{}] {} events", i + 1, c.len())).collect::<Vec<_>>())
                    .interact_opt()
                {
                    Ok(Some(s)) => {
                        let actual = clusters.iter().enumerate().filter(|(i, _)| *i != idx1).nth(s).map(|(i, _)| i).unwrap_or(idx1);
                        actual
                    }
                    Ok(None) | Err(_) => continue,
                };

                let merged: Vec<i64> = clusters[idx1].iter().chain(clusters[idx2].iter()).cloned().collect();
                let mut new_clusters: Vec<Vec<i64>> = clusters.into_iter().enumerate()
                    .filter(|(i, _)| *i != idx1 && *i != idx2)
                    .map(|(_, c)| c)
                    .collect();
                new_clusters.push(merged);
                clusters = new_clusters;
            }
            3 => {
                // Split cluster
                let cluster_idx = match Select::new()
                    .with_prompt("Select cluster to split")
                    .items(&clusters.iter().enumerate().map(|(i, c)| format!("[{}] {} events", i + 1, c.len())).collect::<Vec<_>>())
                    .interact_opt()
                {
                    Ok(Some(s)) => s,
                    Ok(None) | Err(_) => continue,
                };

                let event_labels: Vec<String> = clusters[cluster_idx].iter().map(|id| {
                    let event = events.iter().find(|e| e.id == *id);
                    let path = event.and_then(|e| extract_path_from_event(&e.event)).unwrap_or_default();
                    format!("[{}] {}", id, path)
                }).collect();

                let selected = match MultiSelect::new()
                    .with_prompt("Select events to extract into new cluster")
                    .items(&event_labels)
                    .interact_opt()
                {
                    Ok(Some(s)) => s,
                    Ok(None) | Err(_) => continue,
                };

                if selected.is_empty() {
                    continue;
                }

                let to_extract: Vec<i64> = selected.iter().map(|&idx| clusters[cluster_idx][idx]).collect();
                let remaining: Vec<i64> = clusters[cluster_idx].iter().filter(|id| !to_extract.contains(id)).cloned().collect();

                clusters[cluster_idx] = remaining;
                clusters.push(to_extract);
                clusters.retain(|c| !c.is_empty());
            }
            4 => {
                // Create new empty cluster
                clusters.push(Vec::new());

                let all_event_ids: Vec<String> = events.iter().map(|e| e.id.to_string()).collect();
                let selected = match MultiSelect::new()
                    .with_prompt("Select events for new cluster")
                    .items(&all_event_ids)
                    .interact_opt()
                {
                    Ok(Some(s)) => s,
                    Ok(None) | Err(_) => {
                        clusters.pop();
                        continue;
                    }
                };

                let new_idx = clusters.len() - 1;
                for &idx in &selected {
                    let event_id = events[idx].id;
                    for cluster in &mut clusters {
                        cluster.retain(|id| *id != event_id);
                    }
                    clusters[new_idx].push(event_id);
                }
                clusters.retain(|c| !c.is_empty());
            }
            5 => {
                // Delete empty cluster
                let empty_clusters: Vec<usize> = clusters.iter().enumerate()
                    .filter(|(_, c)| c.is_empty())
                    .map(|(i, _)| i)
                    .collect();

                if empty_clusters.is_empty() {
                    println!("No empty clusters to delete.");
                    continue;
                }

                let idx = match Select::new()
                    .with_prompt("Select empty cluster to delete")
                    .items(&empty_clusters.iter().map(|i| format!("Cluster {}", i + 1)).collect::<Vec<_>>())
                    .interact_opt()
                {
                    Ok(Some(s)) => empty_clusters[s],
                    Ok(None) | Err(_) => continue,
                };

                clusters.remove(idx);
            }
            6 => {
                // Commit a cluster
                let cluster_idx = match Select::new()
                    .with_prompt("Select cluster to commit")
                    .items(&clusters.iter().enumerate().map(|(i, c)| format!("[{}] {} events", i + 1, c.len())).collect::<Vec<_>>())
                    .interact_opt()
                {
                    Ok(Some(s)) => s,
                    Ok(None) | Err(_) => continue,
                };

                let message: String = match Input::new()
                    .with_prompt("Commit message")
                    .interact_text()
                {
                    Ok(m) => m,
                    Err(_) => continue,
                };

                if message.is_empty() {
                    println!("Commit message cannot be empty.");
                    continue;
                }

                let event_ids: Vec<String> = clusters[cluster_idx].iter().map(|id| id.to_string()).collect();
                commit_events(Some(event_ids.join(",")), message);
                clusters.remove(cluster_idx);
                println!("Press Enter to continue...");
                let _: String = Input::new().interact_text().unwrap_or_default();
            }
            7 => {
                // Commit all clusters
                if clusters.is_empty() {
                    println!("No clusters to commit.");
                    continue;
                }

                let confirm = match Select::new()
                    .with_prompt(&format!("Commit all {} clusters?", clusters.len()))
                    .items(&["Yes, commit all", "No, go back"])
                    .default(1)
                    .interact_opt()
                {
                    Ok(Some(s)) => s == 0,
                    Ok(None) | Err(_) => continue,
                };

                if !confirm {
                    continue;
                }

                for (i, cluster) in clusters.iter().enumerate() {
                    if cluster.is_empty() {
                        continue;
                    }
                    let event_ids: Vec<String> = cluster.iter().map(|id| id.to_string()).collect();
                    let message = format!("Auto-commit cluster {}", i + 1);
                    commit_events(Some(event_ids.join(",")), message);
                }

                println!("All clusters committed.");
                return;
            }
            8 => {
                // Quit
                println!("Quitting without committing.");
                return;
            }
            _ => {}
        }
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

fn should_ignore(path: &Path, root: &Path) -> bool {
    let relative = match path.strip_prefix(root) {
        Ok(p) => p,
        Err(_) => return false,
    };

    let components: Vec<_> = relative.components().collect();

    for component in &components {
        if let std::path::Component::Normal(name) = component {
            let name_str = name.to_string_lossy();

            if name_str == ".chrononaut" || name_str == ".git"
                || name_str == "node_modules" || name_str == "target"
                || name_str == "__pycache__" || name_str == ".venv"
                || name_str == "venv" || name_str == "dist"
                || name_str == "build" || name_str == ".next"
                || name_str == ".cache" || name_str == ".DS_Store"
            {
                return true;
            }
        }
    }

    false
}

fn scan_filesystem() {
    let root = std::env::current_dir().expect("Failed to get current directory");
    let chrononaut_dir = root.join(".chrononaut");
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

    let events = store.list_events(None, None, Some(100000)).expect("Failed to list events");
    let snapshot = projection::Snapshot::from_events(&events);
    let last_event_id = snapshot.event_id;

    println!("Scanning filesystem (last known state: {} files)...", snapshot.file_count());

    let mut on_disk = std::collections::HashMap::new();

    fn walk_dir(dir: &Path, root: &Path, on_disk: &mut std::collections::HashMap<PathBuf, (u64, [u8; 32])>) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if should_ignore(&path, root) {
                    continue;
                }
                if path.is_file() {
                    if let Ok(metadata) = std::fs::metadata(&path) {
                        let size = metadata.len();
                        let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
                        let content_hash = match std::fs::read(&path) {
                            Ok(data) => *blake3::hash(&data).as_bytes(),
                            Err(_) => continue,
                        };
                        on_disk.insert(relative, (size, content_hash));
                    }
                } else if path.is_dir() {
                    walk_dir(&path, root, on_disk);
                }
            }
        }
    }

    walk_dir(&root, &root, &mut on_disk);

    let mut created = 0u64;
    let mut modified = 0u64;
    let mut deleted = 0u64;

    for (rel_path, (size, content_hash)) in &on_disk {
        match snapshot.get_file(rel_path) {
            Some(entry) => {
                if entry.content_hash != *content_hash {
                    let event = events::Event::ModifyChunk {
                        path: rel_path.to_path_buf(),
                        offset: 0,
                        old_hash: Some(entry.content_hash),
                        new_hash: *content_hash,
                        old_len: Some(entry.size),
                        new_len: *size,
                    };
                    let _ = store.append("main", Some(last_event_id), &event);
                    modified += 1;
                }
            }
            None => {
                let event = events::Event::CreateFile {
                    path: rel_path.to_path_buf(),
                    content_hash: *content_hash,
                    size: *size,
                };
                let _ = store.append("main", Some(last_event_id), &event);
                created += 1;
            }
        }
    }

    for (rel_path, _entry) in &snapshot.files {
        if !on_disk.contains_key(rel_path) {
            let event = events::Event::DeleteFile {
                path: rel_path.clone(),
            };
            let _ = store.append("main", Some(last_event_id), &event);
            deleted += 1;
        }
    }

    if created == 0 && modified == 0 && deleted == 0 {
        println!("No differences found. Filesystem matches last known state.");
    } else {
        println!("Scan complete:");
        println!("  {} files created (on disk but not tracked)", created);
        println!("  {} files modified (content changed)", modified);
        println!("  {} files deleted (tracked but missing from disk)", deleted);
    }
}

fn pull_from_git() {
    let root = std::env::current_dir().expect("Failed to get current directory");
    let chrononaut_dir = root.join(".chrononaut");
    if !chrononaut_dir.exists() {
        eprintln!("Chrononaut not initialized. Run 'chrononaut init' first.");
        return;
    }

    let repo = match git2::Repository::open(&root) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Failed to open git repository: {}", e);
            return;
        }
    };

    let remote_name = "origin";

    println!("Fetching from {}...", remote_name);
    let mut remote = match repo.find_remote(remote_name) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Remote '{}' not found: {}", remote_name, e);
            return;
        }
    };

    let mut callbacks = git2::RemoteCallbacks::new();
    callbacks.credentials(|_url, _username, _allowed| {
        git2::Cred::default()
    });

    let mut fetch_options = git2::FetchOptions::new();
    fetch_options.remote_callbacks(callbacks);

    if let Err(e) = remote.fetch(&[] as &[&str], Some(&mut fetch_options), None) {
        eprintln!("Failed to fetch: {}", e);
        return;
    }

    println!("Merging remote changes...");

    let remote_branch = match repo.find_branch("origin/main", git2::BranchType::Remote) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Remote branch 'origin/main' not found: {}", e);
            eprintln!("Running scan instead...");
            scan_filesystem();
            return;
        }
    };

    let remote_annotated = match repo.reference_to_annotated_commit(remote_branch.get()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Failed to get remote commit: {}", e);
            return;
        }
    };

    let analysis = repo.merge_analysis(&[&remote_annotated]).unwrap_or_else(|e| {
        eprintln!("Merge analysis failed: {}", e);
        std::process::exit(1);
    });

    if analysis.0.is_up_to_date() {
        println!("Already up to date.");
    } else if analysis.0.is_fast_forward() {
        let oid = remote_annotated.id();
        let commit = repo.find_commit(oid).unwrap();
        let mut head_ref = repo.head().unwrap();
        head_ref.set_target(commit.id(), "fast-forward pull").unwrap();
        repo.checkout_tree(commit.as_object(), None).unwrap();
        println!("Fast-forwarded to {}", &oid.to_string()[..8]);
    } else if analysis.0.is_normal() {
        repo.merge(&[&remote_annotated], None, None).unwrap_or_else(|e| {
            eprintln!("Merge failed: {}", e);
            std::process::exit(1);
        });

        let mut index = repo.index().unwrap();
        if index.has_conflicts() {
            eprintln!("Merge conflicts detected. Resolve manually.");
            repo.cleanup_state().unwrap_or(());
            return;
        }

        let sig = repo.signature().unwrap();
        let head_commit = repo.head().unwrap().peel_to_commit().unwrap();
        let remote_commit = repo.find_commit(remote_annotated.id()).unwrap();
        let tree_oid = index.write_tree().unwrap();
        let tree = repo.find_tree(tree_oid).unwrap();
        repo.commit(
            Some("HEAD"),
            &sig,
            &sig,
            "Merge remote-tracking branch 'origin/main'",
            &tree,
            &[&head_commit, &remote_commit],
        ).unwrap();
        repo.cleanup_state().unwrap_or(());
        println!("Merged remote changes.");
    } else {
        eprintln!("Merge strategy not supported for this state.");
        return;
    }

    println!("Importing new git commits...");
    let events_db = chrononaut_dir.join("stream.db");
    let store = match events::EventStore::open(&events_db) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to open event store: {}", e);
            return;
        }
    };

    let importer = git::GitImporter::new(&repo, &store);
    match importer.import_all() {
        Ok(count) => {
            if count > 0 {
                println!("Imported {} new git commits into Chrononaut", count);
            } else {
                println!("No new git commits to import.");
            }
        }
        Err(e) => {
            eprintln!("Failed to import git history: {}", e);
        }
    }

    println!("Scanning for filesystem changes...");
    scan_filesystem();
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
