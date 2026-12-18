use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

#[derive(Debug, Parser)]
#[command(
    name = "skillloom",
    version,
    about = "Multi-Agent Skill SSOT Manager & Guardian",
    propagate_version = true
)]
pub struct Cli {
    /// Emit machine-readable JSON output instead of human tables.
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// List installed (or all registered) AI coding agents and their skill discovery modes.
    Agents {
        /// Include agents not currently detected on disk.
        #[arg(long)]
        all: bool,
    },

    /// Audit Hub, dev sources, and all agents for duplicates, shadows, drift, and broken links.
    Doctor,

    /// Display the Skill × Agent distribution matrix.
    Status,

    /// Sync declared dev sources and agent symlinks/copies transactionally.
    Sync {
        /// Preview planned actions without modifying the filesystem.
        #[arg(long)]
        dry_run: bool,
        /// Backup and replace duplicate real directories in DedicatedDir agents with symlinks.
        #[arg(long)]
        replace_copies: bool,
        /// Backup and remove shadowing copies/links inside NativeHub agents (e.g. Codex, Qoder).
        #[arg(long)]
        clean_shadows: bool,
    },

    /// Show file-level and unified text diff between an agent's copy and Hub (or any two paths).
    Diff {
        /// Skill name to compare against Hub (used with --agent).
        skill: Option<String>,
        /// Agent id whose local copy is compared against Hub.
        #[arg(long)]
        agent: Option<String>,
        /// Compare two explicit directory paths directly instead of Hub vs agent.
        #[arg(long, num_args = 2, value_names = ["LEFT", "RIGHT"])]
        paths: Option<Vec<PathBuf>>,
    },

    /// Search the public skills.sh directory for community and official skills.
    Search {
        /// Search keyword (e.g. grill-me, react, postgres).
        query: String,
        /// Maximum number of results to return (1-50).
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },

    /// Install skill(s) from a local dir, .skill/.zip archive, Git URL, or owner/repo[@skill].
    Install {
        /// Source specifier (local path, .skill/.zip, git URL, or owner/repo[@skill]).
        source: String,
        /// Select specific skill name(s) when installing from a multi-skill repository.
        #[arg(long = "skill")]
        skills: Vec<String>,
        /// Target DedicatedDir agents to enable and link immediately (comma-separated).
        #[arg(long, value_delimiter = ',')]
        agents: Vec<String>,
        /// When installing from a local directory, mount as a dev_source symlink instead of copying.
        #[arg(long)]
        link_dev: bool,
        /// Overwrite an existing Hub skill (backs up previous version for undo).
        #[arg(long)]
        force: bool,
    },

    /// Unbind a skill from specific DedicatedDir agents without removing it from Hub.
    Detach {
        /// Skill name to detach.
        skill: String,
        /// Comma-separated agent IDs to detach from.
        #[arg(long, required = true, value_delimiter = ',')]
        agents: Vec<String>,
    },

    /// Ref-counted safe uninstall of a skill from Hub (never deletes dev_sources source code).
    Uninstall {
        /// Skill name to uninstall.
        skill: String,
        /// Automatically detach all referencing DedicatedDir agents first.
        #[arg(long)]
        detach_all: bool,
        /// Force removal even if references exist (implies --detach-all).
        #[arg(long)]
        force: bool,
    },

    /// Inspect all active agent references and config side-effect hits (AGENTS.md / settings.json).
    Refs {
        /// Skill name to inspect.
        skill: String,
    },

    /// Check remote updates (--check) or transactionally update a locked Git/skills.sh skill.
    Update {
        /// Specific skill name to check or update.
        skill: Option<String>,
        /// Check for updates without modifying any files.
        #[arg(long)]
        check: bool,
    },

    /// Promote a local-only skill from an agent into Hub or a dev directory + Hub mount.
    Promote {
        /// Source agent id (e.g. codex, workbuddy).
        agent: String,
        /// Skill directory name to promote.
        skill: String,
        /// Destination tier: hub (~/.agents/skills) or dev (~/dev/skills + hub symlink).
        #[arg(long, value_enum, default_value_t = PromoteTarget::Hub)]
        to: PromoteTarget,
        /// Explicit dev root directory when `--to dev` (defaults to ~/dev/skills).
        #[arg(long)]
        dev_root: Option<PathBuf>,
    },

    /// Reverse-absorb skills installed directly inside individual agents.
    Absorb {
        #[command(subcommand)]
        action: AbsorbSubcommand,
    },

    /// Watch all installed agent skills directories in real time for newly dropped skills.
    Watch {
        /// Enable AutoSafe mode (auto-absorb new skills & identical copies; pause on drift conflicts).
        #[arg(long)]
        auto: bool,
        /// Write-stability debounce duration in milliseconds.
        #[arg(long, default_value_t = 1500)]
        debounce_ms: u64,
    },

    /// List recorded reversible transactions.
    History,

    /// Roll back the latest (or specified) transaction.
    Undo {
        /// Optional specific transaction ID (defaults to latest non-undone transaction).
        tx_id: Option<String>,
    },

    /// Prune older backup folders and transaction journals, keeping the newest N.
    PruneBackups {
        /// Number of most recent transactions to retain.
        #[arg(long, default_value_t = 20)]
        keep: usize,
    },

    /// Audit prompt token budgets per agent & detect stale or heavy skills to reclaim context.
    Audit {
        /// Mark skills inactive for at least N days as stale.
        #[arg(long, default_value_t = 30)]
        stale_days: u64,
        /// Flag skills whose startup description costs at least N tokens as heavy.
        #[arg(long, default_value_t = 200)]
        heavy_tokens: u64,
    },

    /// Cold-archive an active skill to reclaim 100% of its prompt tokens (or list archived skills).
    Archive {
        /// Skill name to move to cold storage (omit when using --list).
        skill: Option<String>,
        /// List all cold-archived skills.
        #[arg(long)]
        list: bool,
    },

    /// Restore a cold-archived skill back into Hub and re-link its previous agents.
    Restore {
        /// Archived skill name to restore.
        skill: String,
    },

    /// Manage custom dev skills folders and symlink dev skills directly to specific coding agents
    /// (without mounting them into ~/.agents/skills/).
    Dev {
        #[command(subcommand)]
        action: DevSubcommand,
    },
}

#[derive(Debug, Subcommand)]
pub enum DevSubcommand {
    /// List configured custom dev skills folders.
    Roots,
    /// Add a custom dev skills folder to manifest.toml.
    AddRoot {
        /// Directory path containing self-developed skill folders (supports ~).
        path: String,
    },
    /// Remove a custom dev skills folder from manifest.toml.
    RemoveRoot {
        /// Directory path to remove (supports ~).
        path: String,
    },
    /// List all self-developed skills discovered across configured dev folders.
    List,
    /// Symlink a dev skill directly into specific coding agents (bypassing ~/.agents/skills/).
    Link {
        /// Dev skill directory name.
        skill: String,
        /// Comma-separated coding agent IDs (e.g. claude,codex,cursor).
        #[arg(long, required = true, value_delimiter = ',')]
        agents: Vec<String>,
    },
    /// Remove direct symlinks for a dev skill from specific coding agents.
    Unlink {
        /// Dev skill directory name.
        skill: String,
        /// Comma-separated coding agent IDs to unlink from.
        #[arg(long, required = true, value_delimiter = ',')]
        agents: Vec<String>,
    },
    /// Mount a dev skill into ~/.agents/skills/ (Hub) so Hub-only agents (e.g. Antigravity) load it.
    Mount {
        /// Dev skill directory name.
        skill: String,
    },
    /// Unmount a dev skill from ~/.agents/skills/ (Hub) back to direct-link mode (preserves source).
    Unmount {
        /// Dev skill directory name.
        skill: String,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum PromoteTarget {
    Hub,
    Dev,
}

#[derive(Debug, Subcommand)]
pub enum AbsorbSubcommand {
    /// Scan all agents for unmanaged real skill directories and refresh the pending queue.
    Scan,
    /// List persisted pending intake candidates.
    List,
    /// Resolve a pending candidate by ID (`<agent>/<skill>`).
    Apply {
        /// Candidate ID (e.g. `claude/my-skill`).
        id: String,
        /// Resolution action to apply.
        #[arg(long, value_enum)]
        action: AbsorbActionArg,
        /// Additional DedicatedDir agents to link when `--action absorb` (comma-separated).
        #[arg(long, value_delimiter = ',')]
        also_link: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum AbsorbActionArg {
    Absorb,
    Dedup,
    OverwriteHub,
    KeepHub,
    LocalOnly,
    Override,
}
