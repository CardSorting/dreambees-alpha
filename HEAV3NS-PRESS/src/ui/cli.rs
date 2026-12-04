// [LAYER: UI]
//! Command Line Interface definition for HEAV3NS-PRESS.
//! Ergonomic commands for publishing, self-healing, backups, MCP agent server, and autonomous operation.

use clap::{Args, Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(
    name = "heav3ns-press",
    author = "HEAV3NS-PRESS Contributors",
    version = "1.0.0",
    about = "RUST-NATIVE. AUTONOMOUS. DEPLOY-AND-ABANDON PUBLISHING INFRASTRUCTURE.",
    long_about = "Hypercompact, self-governing publishing infrastructure that assumes complete responsibility for its continued operation."
)]
pub struct Cli {
    #[arg(short, long, default_value = ".heav3ns", help = "Base data directory")]
    pub dir: String,

    #[arg(
        long,
        global = true,
        help = "Output machine-readable JSON for autonomous agents"
    )]
    pub json: bool,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    #[command(
        about = "Bootstrap directories, validate environment, and seed initial welcome content"
    )]
    Init,

    #[command(about = "Start the autonomous HTTP web server and background supervisor")]
    Serve(ServeArgs),

    #[command(about = "Quick one-line or structured operational status summary")]
    Status,

    #[command(about = "Publish or schedule a new post or markdown file")]
    Publish(PublishArgs),

    #[command(about = "List published or draft content items")]
    List(ListArgs),

    #[command(about = "Get details of a content item by slug or ID")]
    Get(GetArgs),

    #[command(about = "Full-text keyword search across published content")]
    Search(SearchArgs),

    #[command(about = "Inspect immutable revision history for a content item")]
    Revisions(RevisionsArgs),

    #[command(about = "Atomically rollback a content item to a historical version number")]
    Rollback(RollbackArgs),

    #[command(about = "Run deep health diagnostics and host environment inspection")]
    Doctor,

    #[command(about = "Trigger immediate state reconciliation and self-healing")]
    Heal,

    #[command(about = "Manage cryptographically verified backups")]
    Backup(BackupArgs),

    #[command(about = "Inspect and manage quarantined corrupted or isolated records")]
    Quarantine(QuarantineArgs),

    #[command(about = "Export all content items to a portable Markdown directory")]
    Export(ExportArgs),

    #[command(about = "Import content items from a portable Markdown directory")]
    Import(ImportArgs),

    #[command(about = "Run a single autonomous operational cycle (for cron or headless runners)")]
    Tick,

    #[command(about = "Inspect and manage the JoyRide bounded execution cache")]
    Cache(CacheArgs),

    #[command(about = "Inspect and operate the BroccoliQueue background job processor")]
    Queue(QueueArgs),

    #[command(about = "Start the Model Context Protocol (MCP) stdio server for AI coding agents")]
    Mcp,
}

#[derive(Args, Debug)]
pub struct ServeArgs {
    #[arg(short, long, default_value = "8080", help = "Port to listen on")]
    pub port: u16,

    #[arg(long, default_value = "127.0.0.1", help = "Host address to bind to")]
    pub host: String,

    #[arg(
        long,
        default_value = "5",
        help = "Autonomous background tick interval in seconds"
    )]
    pub tick_interval_secs: u64,
}

#[derive(Args, Debug)]
pub struct PublishArgs {
    #[arg(help = "Slug or path to .md file")]
    pub target: String,

    #[arg(short, long, help = "Title (if target is slug)")]
    pub title: Option<String>,

    #[arg(short, long, help = "Body markdown text (if target is slug)")]
    pub body: Option<String>,

    #[arg(short, long, default_value = "Architect", help = "Author name")]
    pub author: String,

    #[arg(long, help = "Comma-separated tags (e.g. rust,autonomous,cms)")]
    pub tags: Option<String>,

    #[arg(long, help = "Future ISO 8601 timestamp for scheduled publishing")]
    pub schedule: Option<String>,

    #[arg(long, help = "Create as draft rather than publishing immediately")]
    pub draft: bool,
}

#[derive(Args, Debug)]
pub struct ListArgs {
    #[arg(short, long, help = "Include drafts and archived items")]
    pub all: bool,

    #[arg(short, long, default_value = "50", help = "Maximum items to display")]
    pub limit: usize,
}

#[derive(Args, Debug)]
pub struct GetArgs {
    #[arg(help = "Slug or ID of content item")]
    pub slug: String,
}

#[derive(Args, Debug)]
pub struct SearchArgs {
    #[arg(help = "Keyword search query")]
    pub query: String,

    #[arg(short, long, default_value = "20", help = "Maximum items to return")]
    pub limit: usize,
}

#[derive(Args, Debug)]
pub struct RevisionsArgs {
    #[arg(help = "Slug or ID of content item")]
    pub slug: String,
}

#[derive(Args, Debug)]
pub struct RollbackArgs {
    #[arg(help = "Slug or ID of content item")]
    pub slug: String,

    #[arg(help = "Target version number to restore")]
    pub version: u64,
}

#[derive(Args, Debug)]
pub struct BackupArgs {
    #[arg(long, help = "Restore state from specified backup ID")]
    pub restore: Option<String>,

    #[arg(long, help = "List available backups")]
    pub list: bool,
}

#[derive(Args, Debug)]
pub struct QuarantineArgs {
    #[command(subcommand)]
    pub command: Option<QuarantineCommands>,
}

#[derive(Subcommand, Debug)]
pub enum QuarantineCommands {
    #[command(about = "List all quarantined entries")]
    List,

    #[command(about = "Inspect raw payload of a quarantine entry")]
    Inspect { id: String },

    #[command(about = "Mark a quarantine entry resolved (discarded or restored)")]
    Resolve {
        id: String,
        #[arg(
            short,
            long,
            default_value = "discard",
            help = "Resolution: 'discard' or 'restore'"
        )]
        action: String,
    },
}

#[derive(Args, Debug)]
pub struct ExportArgs {
    #[arg(help = "Output directory for exported Markdown files")]
    pub out: String,
}

#[derive(Args, Debug)]
pub struct ImportArgs {
    #[arg(help = "Directory containing Markdown files to import")]
    pub from: String,
}

#[derive(Args, Debug)]
pub struct CacheArgs {
    #[command(subcommand)]
    pub command: Option<CacheCommands>,
}

#[derive(Subcommand, Debug)]
pub enum CacheCommands {
    #[command(about = "Display JoyRide execution cache performance and memory metrics")]
    Stats,
    #[command(about = "Completely purge the JoyRide execution cache")]
    Clear,
    #[command(about = "Trigger memory pressure eviction pass")]
    Pressure {
        #[arg(short, long, help = "Target memory ceiling in bytes")]
        target_bytes: Option<usize>,
    },
    #[command(about = "Explain cache entry provenance, validity, and eviction readiness")]
    Explain {
        #[arg(help = "Cache entry key to inspect")]
        key: String,
    },
    #[command(about = "Invalidate cache entries by key, prefix, tag, or scope")]
    Invalidate {
        #[arg(short, long, help = "Exact key to invalidate")]
        key: Option<String>,
        #[arg(short, long, help = "Key prefix to invalidate")]
        prefix: Option<String>,
        #[arg(short, long, help = "Tag to invalidate")]
        tag: Option<String>,
        #[arg(short, long, help = "Scope to invalidate")]
        scope: Option<String>,
    },
}

#[derive(Args, Debug)]
pub struct QueueArgs {
    #[command(subcommand)]
    pub command: Option<QueueCommands>,
}

#[derive(Subcommand, Debug)]
pub enum QueueCommands {
    #[command(about = "Display BroccoliQueue background queue metrics")]
    Stats {
        #[arg(short, long, help = "Specific queue namespace")]
        name: Option<String>,
    },
    #[command(about = "List jobs in the queue")]
    List {
        #[arg(short, long, help = "Filter by queue namespace")]
        name: Option<String>,
        #[arg(
            short,
            long,
            help = "Filter by state: waiting, active, delayed, completed, failed, cancelled"
        )]
        state: Option<String>,
        #[arg(short, long, default_value = "50", help = "Maximum items to return")]
        limit: usize,
    },
    #[command(about = "Enqueue a new background task")]
    Enqueue {
        #[arg(
            short,
            long,
            help = "Queue namespace (e.g. syndication, backup, media)"
        )]
        name: String,
        #[arg(short, long, help = "JSON payload string")]
        payload: String,
        #[arg(short, long, help = "Task priority (higher runs first)")]
        priority: Option<i32>,
        #[arg(short, long, help = "Delay in milliseconds before eligible")]
        delay_ms: Option<u64>,
        #[arg(short, long, help = "Idempotency key for deduplication")]
        idempotency_key: Option<String>,
    },
    #[command(about = "Claim available jobs for a worker")]
    Claim {
        #[arg(short, long, help = "Worker identifier")]
        worker: String,
        #[arg(short, long, help = "Specific queue namespace to claim from")]
        name: Option<String>,
        #[arg(short, long, default_value = "1", help = "Number of jobs to claim")]
        limit: usize,
    },
    #[command(about = "Retry a terminal Failed or Cancelled job")]
    Retry {
        #[arg(help = "Job ID to retry")]
        id: String,
    },
    #[command(about = "Retry all terminal Failed jobs in a queue or across all queues")]
    RetryAll {
        #[arg(short, long, help = "Specific queue namespace")]
        name: Option<String>,
    },
    #[command(about = "Clear and purge terminal Failed jobs from the Dead-Letter Queue")]
    ClearFailed {
        #[arg(short, long, help = "Specific queue namespace")]
        name: Option<String>,
    },
    #[command(about = "Scan and promote delayed jobs whose backoff/delay has expired to Waiting")]
    PromoteDelayed {
        #[arg(short, long, help = "Specific queue namespace")]
        name: Option<String>,
    },
    #[command(about = "Drain and discard waiting jobs from a queue namespace")]
    Drain {
        #[arg(help = "Queue namespace to drain")]
        name: String,
    },
    #[command(about = "Report task progress percentage and optional message")]
    Progress {
        #[arg(short, long, help = "Job ID")]
        id: String,
        #[arg(short, long, help = "Fencing claim token")]
        token: String,
        #[arg(short, long, help = "Progress percentage (0-100)")]
        percent: u8,
        #[arg(short, long, help = "Progress message")]
        message: Option<String>,
    },
    #[command(about = "Pause worker claims for a queue namespace")]
    Pause {
        #[arg(help = "Queue namespace to pause")]
        name: String,
    },
    #[command(about = "Resume worker claims for a queue namespace")]
    Resume {
        #[arg(help = "Queue namespace to resume")]
        name: String,
    },
    #[command(about = "Prune terminal jobs older than retention window")]
    Purge {
        #[arg(
            short,
            long,
            default_value = "86400000",
            help = "Retention window in ms (default 24h)"
        )]
        retention_ms: u64,
        #[arg(short, long, default_value = "100", help = "Batch limit")]
        limit: usize,
    },
}
