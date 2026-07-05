# Chrononaut

Automatic version control that captures every edit silently. No commits, no interruptions. Work in a fugue state, then surface to review and commit when ready.

Chrononaut runs in the background watching your filesystem. Every file create, delete, modify, rename, and move is recorded as an event. When you are ready, you review the events, group them into commits, and name them yourself. Git becomes a publishing mechanism, not a capture mechanism.


## Core Concept

Traditional version control requires you to stop working, stage changes, write a commit message, and commit. This breaks flow. Chrononaut flips this: capture everything automatically, decide later.

The workflow:

1. Initialize Chrononaut in your project directory.
2. Start the watcher. Chrononaut silently records every filesystem change.
3. Code freely. No commits. No interruptions. Just flow.
4. When ready, run `chrononaut edit`. Review your events interactively, group them into logical commits, name them, and commit.
5. Optionally use `chrononaut suggest` to get algorithmic cluster suggestions as a starting point -- but you are always in control.
6. Push to git when ready.


## Architecture

Chrononaut uses an event-sourced architecture. Events are truth. Snapshots are projections derived from events. Git commits are projections derived from events.

### Data Flow

Filesystem changes are detected by a file watcher (notify crate). Changes are chunked using FastCDC (content-defined chunking) for efficient storage. Events are stored in a SQLite database. From the event stream, Chrononaut can project snapshots (state at any point in time), diffs (changes between two points), and git commits.

### Storage Layout

Each project gets a `.chrononaut` directory containing:

- `stream.db` -- SQLite database of all events
- `chunks/` -- Content-addressable chunk storage with zstd compression, organized in two-level hash directories
- `refs/` -- Branch references and HEAD pointer
- `config.toml` -- (reserved for future use)

### Event Types

Chrononaut tracks the following event types:

- **CreateFile** -- New file created, stores content hash and size
- **DeleteFile** -- File removed
- **RenameFile** -- File renamed (content similarity above 70%)
- **MoveFile** -- File moved to new location
- **ModifyChunk** -- File content changed, stores new content hash
- **MoveFunction** -- Function or type moved between files
- **Undo** / **Redo** -- Time travel operations
- **Branch** / **Merge** -- Branching operations
- **Checkpoint** -- Named snapshots


## Installation

Chrononaut is written in Rust. Build from source:

```
cargo build --release
```

The binary will be at `target/release/chrononaut`.


## Quick Start

```
chrononaut init
chrononaut watch
```

This initializes Chrononaut in the current directory and starts watching for changes. The watcher runs in the foreground. Press Ctrl+C to stop.

Open another terminal and work normally. Chrononaut records everything in the background.

When ready to commit:

```
chrononaut edit
```

This opens an interactive TUI where you review events, group them into commits, and commit with your own messages. The auto-clustering algorithm provides suggestions, but you are always in control.


## CLI Commands

### Initialization

**`chrononaut init`**

Creates the `.chrononaut` directory with the SQLite database, chunk storage, and refs directory.


### Watching

**`chrononaut watch`**

Starts the file watcher. Runs in the foreground. Detects file creates, deletes, modifications, renames, and moves. Chunks changed files using FastCDC and stores them with zstd compression. Records events in the SQLite database with full content hashing (blake3).

The watcher also monitors `.git` for new commits. When you run `git pull`, `git commit`, or any git operation that creates commits, the daemon automatically imports them as Checkpoint events. No manual import needed.


### Scanning

**`chrononaut scan`**

Scans the current filesystem and compares against the last known state. Generates events for any files that were created, modified, or deleted while the watcher was not running. Useful after `git pull` or when the daemon was offline.

Outputs a summary of changes found:
- Files on disk but not tracked (creates)
- Files with changed content (modifies)
- Files tracked but missing from disk (deletes)


### Events

**`chrononaut events`**

Lists recent events.

Flags:
- `--since <time>` -- Filter by time (e.g., "2h", "30m", "1d")
- `--type <type>` -- Filter by event type
- `--file <path>` -- Filter by file path


### Snapshots

**`chrononaut snapshot`**

Shows the state of all tracked files at a point in time.

Flags:
- `--at <time>` -- Time to snapshot (e.g., "2h", "30m", "1d")


### Diffs

**`chrononaut diff`**

Shows differences between two points in time. Displays added, modified, and removed files with their content hashes and sizes.

Flags:
- `--at1 <time>` -- First time point
- `--at2 <time>` -- Second time point


### Auto-Clustering (Optional Assistant)

**`chrononaut suggest`**

Analyzes events and suggests commit clusters using the Leiden community detection algorithm with multiple similarity signals. This is an optional assistant -- use it as a starting point for `chrononaut edit`, or ignore it entirely and organize commits manually.

Flags:
- `--since <time>` -- Time range to analyze
- `--resolution <float>` -- Leiden resolution parameter. Higher values produce more clusters. Default: 1.0
- `--min-size <int>` -- Minimum events per cluster. Default: 2

The output shows each cluster with its event count, file count, time range, and the event IDs belonging to it. Below the clusters, an event-to-cluster mapping shows which cluster each event was assigned to.

**Important:** Auto-clustering is a suggestion, not a decision. The algorithm does not understand your intent, the semantic meaning of your changes, or the story you want your commits to tell. Always review and edit clusters before committing. Use `chrononaut edit` to start with suggestions and refine them interactively, or build commits from scratch.


### Interactive Edit (Primary Workflow)

**`chrononaut edit`**

The primary way to create commits. Interactive TUI for reviewing events, organizing them into clusters, and committing. Starts with auto-suggested clusters from the Leiden algorithm as a convenience, but you can modify, reject, or replace them entirely.

Flags:
- `--since <time>` -- Time range to analyze
- `--resolution <float>` -- Leiden resolution parameter. Higher values produce more clusters. Default: 1.0
- `--min-size <int>` -- Minimum events per cluster. Default: 2

The interactive menu provides:

- **View cluster details** -- See all events in a cluster with paths and event types
- **Move events** -- Select events and move them to a different cluster
- **Merge clusters** -- Combine two clusters into one
- **Split cluster** -- Extract selected events from a cluster into a new one
- **Create new cluster** -- Start an empty cluster and populate it from any events
- **Delete empty cluster** -- Remove clusters with no events
- **Commit a cluster** -- Name and commit a single cluster as a git commit
- **Commit all clusters** -- Commit every cluster with auto-generated messages
- **Quit** -- Exit without committing

You are always in control. The algorithm suggests, you decide.


### Committing

**`chrononaut commit --events <ids> --message <msg>`**

Creates a git commit from the specified Chrononaut events. Also updates the branch tip to the latest committed event.

Flags:
- `--events <ids>` -- Comma-separated event IDs to include
- `--message <msg>` -- Commit message


### Time Travel

**`chrononaut checkout <file>`**

Restores a file to a previous state by reading from the chunk store.

Flags:
- `--at <time>` -- Time to restore to


### Git Integration

**`chrononaut import-git`**

Imports git history into Chrononaut as events.

Flags:
- `--range <from..to>` -- Import a specific range of commits

**`chrononaut export-git`**

Exports Chrononaut events as git commits.

Flags:
- `--events <ids>` -- Comma-separated event IDs to export

**`chrononaut push`**

Pushes the current branch to the git remote named "origin".

**`chrononaut pull`**

Fetches from the git remote, merges remote changes, imports new git commits as events, and scans the filesystem for any missed changes. A convenience command that combines fetch, merge, import, and scan into one step.


### Branching

**`chrononaut branch [name]`**

Without a name, lists all branches with their current branch marked with an asterisk and showing each branch's tip event ID.

With a name, creates a new branch if it does not exist, or switches to it if it does.

Flags:
- `--delete` -- Delete the specified branch

**`chrononaut merge <branch>`**

Merges the specified branch into the current branch.

Flags:
- `--strategy <theirs|ours|manual>` -- Merge strategy. Default: ours


### Maintenance

**`chrononaut stats`**

Shows storage statistics: total events, file creates/deletes/modifies/renames/moves, function moves, total bytes tracked, database size, chunks size, and branch count.

**`chrononaut gc`**

Garbage collects unreferenced chunks from the chunk store. Scans all events to find referenced content hashes, then removes any chunk files not referenced by any event.


## Clustering System (Optional Assistant)

Chrononaut includes an optional auto-clustering system that can suggest commit boundaries. This is a convenience feature, not the primary workflow. You are always in control of what goes into each commit.

The clustering uses a multi-signal approach built on the Leiden algorithm for community detection in graphs. Use `chrononaut suggest` to see raw suggestions, or `chrononaut edit` to start with suggestions and refine them interactively.

### Signals

Seven signals are computed and combined into a weighted similarity graph:

1. **Temporal Signal** -- Events close in time are likely related. Uses a decay function with configurable half-life (default 1800 seconds). Events within the same time window get edges weighted by temporal proximity.

2. **Dependency Signal** -- Files that import or reference each other are related. Parses source files to extract module imports and creates edges between events touching related files. Supports Rust, Python, JavaScript/TypeScript, and Go.

3. **Symbol Signal** -- Tracks symbol definitions (functions, structs, enums, traits, classes) across files. Creates edges between events that touch files sharing the same symbols. Handles MoveFunction events to track symbol movement between files.

4. **Co-change Signal** -- Files that change together frequently are related. Counts how many times pairs of files are modified within the same time window. Filters by minimum co-change count and similarity threshold. Uses directory proximity and co-change frequency to compute edge weights.

5. **Structural Signal** -- Files with similar code structure are related. Extracts structural signatures (function names, struct definitions, import statements) from source code and computes Jaccard similarity between file signatures.

6. **Similarity Signal** -- Files with similar content are related. Computes TF-IDF vectors for file contents and uses cosine similarity to find related files.

7. **Rename Signal** -- Detects file renames by comparing content similarity and path similarity between deleted and created files. Uses blake3 hash comparison for content similarity and path component analysis for path similarity.

### Leiden Algorithm

The Leiden algorithm is a community detection method that optimizes modularity. When used, it works in phases:

1. Each event starts in its own community.
2. Events are moved to neighboring communities if the modularity gain is positive.
3. The algorithm refines communities locally.
4. Phases repeat until no improvement is possible.

The resolution parameter controls cluster granularity. Higher resolution produces more, smaller clusters.

### Two-Test Validation (For Suggestions)

When you use auto-clustering, each suggested cluster passes two conceptual tests as a quality heuristic:

1. **The Revert Test** (safety floor) -- If this commit were reverted, would the codebase still compile? Files that depend on each other must stay together.

2. **The Review Test** (quality goal) -- Can a reviewer understand this commit without reading the others? Prefer smaller, focused commits that each tell one clear story.

These tests are guidelines for the algorithm, not rules for you. You know your code better than any algorithm. Use `chrononaut edit` to override suggestions and organize commits based on your understanding of the changes.


## Dependencies

Core: blake3 (hashing), zstd (compression), rusqlite (database), tokio (async runtime), serde/serde_json/bincode (serialization), thiserror (error handling), hex (encoding).

File watching: notify 7.0.

Git: git2 (libgit2 bindings).

Clustering: petgraph (graph data structures), nalgebra (linear algebra), ordered-float (similarity calculations).

CLI: clap (argument parsing), console (terminal formatting), dialoguer (interactive prompts), indicatif (progress bars).

System tray: tray-icon (reserved for future use).


## Research Backing

The auto-clustering approach is supported by academic research:

- **ColaUntangle** (2025) -- LLM-driven multi-agent framework for commit untangling. Models explicit and implicit dependencies. 44-100% improvement over baselines.

- **UTANGO** (2022) -- Graph-based convolution network for learning embeddings of code changes. Supervised agglomerative clustering.

- **GroupIt** -- DBSCAN clustering with architectural pattern recognition. 4-stage pipeline: primary grouping, summary, semantic grouping, message generation.

- **Synaps** -- AST analysis, git history mining, import graph intelligence. Co-change mining with Jaccard similarity.

- **Co-change Research** (2005-2025) -- Extensive research on evolutionary coupling. Files that change together form meaningful clusters.
