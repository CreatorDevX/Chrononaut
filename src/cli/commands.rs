use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "chrononaut")]
#[command(about = "Automatic version control - capture every edit, commit later")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Initialize Chrononaut in current directory
    Init,

    /// Watch directory and record events (run in background)
    Watch,

    /// Scan filesystem and generate events for missed changes
    Scan,

    /// Show recent events
    Events {
        /// Filter by time (e.g., "2h", "30m", "1d")
        #[arg(short, long)]
        since: Option<String>,

        /// Filter by event type
        #[arg(short, long)]
        r#type: Option<String>,

        /// Filter by file path
        #[arg(short, long)]
        file: Option<String>,
    },

    /// Show snapshot at a point in time
    Snapshot {
        /// Time to snapshot (e.g., "2h", "30m", "1d")
        #[arg(short, long)]
        at: Option<String>,
    },

    /// Show diff between two points in time
    Diff {
        /// First time point
        #[arg(short = 'a', long = "at1")]
        at1: Option<String>,

        /// Second time point
        #[arg(short = 'b', long = "at2")]
        at2: Option<String>,
    },

    /// Suggest commit clusters
    Suggest {
        /// Time range to analyze
        #[arg(short, long)]
        since: Option<String>,

        /// Leiden resolution parameter (higher = more clusters)
        #[arg(short = 'r', long, default_value = "1.0")]
        resolution: f64,

        /// Minimum events per cluster
        #[arg(short = 'm', long, default_value = "2")]
        min_size: usize,
    },

    /// Interactive TUI for editing clusters and committing
    Edit {
        /// Time range to analyze
        #[arg(short, long)]
        since: Option<String>,

        /// Leiden resolution parameter (higher = more clusters)
        #[arg(short = 'r', long, default_value = "1.0")]
        resolution: f64,

        /// Minimum events per cluster
        #[arg(short = 'm', long, default_value = "2")]
        min_size: usize,
    },

    /// Commit events to git
    Commit {
        /// Event IDs to commit (comma separated)
        #[arg(short, long)]
        events: Option<String>,

        /// Commit message
        #[arg(short, long)]
        message: String,
    },

    /// Restore file to a previous state
    Checkout {
        /// File path
        file: String,

        /// Time to restore to
        #[arg(short, long)]
        at: Option<String>,
    },

    /// Import git history into Chrononaut
    ImportGit {
        /// Import all history or specific range
        #[arg(short, long)]
        range: Option<String>,
    },

    /// Export Chrononaut events to git commits
    ExportGit {
        /// Event IDs to export (comma separated)
        #[arg(short, long)]
        events: Option<String>,
    },

    /// Create or switch branches
    Branch {
        /// Branch name (creates if new, switches if exists)
        name: Option<String>,

        /// Delete a branch
        #[arg(short, long)]
        delete: bool,
    },

    /// Merge a branch
    Merge {
        /// Branch name to merge
        branch: String,

        /// Merge strategy: theirs, ours, manual
        #[arg(short, long, default_value = "ours")]
        strategy: String,
    },

    /// Push to git remote
    Push,

    /// Pull from git remote, import new commits, and scan for missed changes
    Pull,

    /// Show storage statistics
    Stats,

    /// Garbage collect unreferenced chunks
    Gc,
}
