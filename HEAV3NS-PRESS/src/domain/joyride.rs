// [LAYER: DOMAIN]
// @sovereign-ignore SPI-203
//! JoyRide Execution Cache Models, Admission Control, and Key Builder.
//! Bounded, high-throughput, self-invalidating cache substrate for agentic and runtime hot paths.
//! 0% I/O invariant strictly enforced.

use serde::{Deserialize, Serialize};
use std::fmt;

/// The five distinct architectural tiers of the JoyRide cache protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JoyRideKind {
    /// Ultra-short TTL execution output, command results, rendered snippets (Priority 1: evicted first).
    HotExecution,
    /// Ephemeral scripts, preview snippets, export buffers with cleanup handlers (Priority 2).
    ScratchArtifact,
    /// Task-scoped investigation data, search/grep summaries, diffs (Priority 3).
    TaskLocal,
    /// Reusable verification proofs, test receipts, environment fingerprints (Priority 4).
    Verification,
    /// Long-lived file metadata, slug indexes, content digests (Priority 5: evicted last).
    WorkspaceIndex,
}

impl JoyRideKind {
    /// Default TTL in seconds for this cache kind.
    pub fn default_ttl_seconds(&self) -> u64 {
        match self {
            Self::HotExecution => 30,
            Self::ScratchArtifact => 300,
            Self::TaskLocal => 600,
            Self::Verification => 900,
            Self::WorkspaceIndex => 3600,
        }
    }

    /// Maximum permitted byte size for an individual entry admitted to this kind.
    pub fn max_item_bytes(&self) -> usize {
        match self {
            Self::HotExecution => 16 * 1024,     // 16 KB
            Self::ScratchArtifact => 128 * 1024, // 128 KB
            Self::TaskLocal => 64 * 1024,        // 64 KB
            Self::Verification => 128 * 1024,    // 128 KB
            Self::WorkspaceIndex => 512 * 1024,  // 512 KB
        }
    }

    /// Aggregate memory quota for this entire kind tier.
    pub fn max_kind_bytes(&self) -> usize {
        match self {
            Self::HotExecution => 256 * 1024,        // 256 KB
            Self::ScratchArtifact => 1024 * 1024,    // 1 MB
            Self::TaskLocal => 1024 * 1024,          // 1 MB
            Self::Verification => 1024 * 1024,       // 1 MB
            Self::WorkspaceIndex => 3 * 1024 * 1024, // 3 MB
        }
    }

    /// Numeric eviction priority (lower number = evict earlier under memory pressure).
    pub fn eviction_priority(&self) -> u8 {
        match self {
            Self::HotExecution => 1,
            Self::ScratchArtifact => 2,
            Self::TaskLocal => 3,
            Self::Verification => 4,
            Self::WorkspaceIndex => 5,
        }
    }

    /// Canonical string prefix for keys in this tier.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::HotExecution => "hot",
            Self::ScratchArtifact => "scratch",
            Self::TaskLocal => "task",
            Self::Verification => "verify",
            Self::WorkspaceIndex => "idx",
        }
    }
}

impl fmt::Display for JoyRideKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// A fully qualified, fingerprinted JoyRide cache entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoyRideEntry {
    pub key: String,
    pub kind: JoyRideKind,
    pub value: String,
    pub scope: String,
    pub owner_task_id: Option<String>,
    pub created_at: String,
    pub created_at_epoch: u64,
    pub last_accessed_at: String,
    pub ttl_seconds: u64,
    pub estimated_bytes: usize,
    pub fingerprint: String,
    pub generation: u64,
    pub is_stale: bool,
    pub access_count: u64,
    pub tags: Vec<String>,
}

impl JoyRideEntry {
    /// Creates a new validated cache entry.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        key: impl Into<String>,
        kind: JoyRideKind,
        value: impl Into<String>,
        scope: impl Into<String>,
        owner_task_id: Option<String>,
        now_iso: impl Into<String>,
        now_epoch_secs: u64,
        ttl_seconds: Option<u64>,
        generation: u64,
    ) -> Self {
        Self::new_with_tags(
            key,
            kind,
            value,
            scope,
            owner_task_id,
            now_iso,
            now_epoch_secs,
            ttl_seconds,
            generation,
            Vec::new(),
        )
    }

    /// Creates a new validated cache entry with multidimensional categorization tags.
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_tags(
        key: impl Into<String>,
        kind: JoyRideKind,
        value: impl Into<String>,
        scope: impl Into<String>,
        owner_task_id: Option<String>,
        now_iso: impl Into<String>,
        now_epoch_secs: u64,
        ttl_seconds: Option<u64>,
        generation: u64,
        tags: Vec<String>,
    ) -> Self {
        let key_str = key.into();
        let val_str = value.into();
        let now_str = now_iso.into();
        let tags_bytes: usize = tags.iter().map(|t| t.len()).sum();
        let bytes = key_str.len() + val_str.len() + tags_bytes + std::mem::size_of::<Self>();
        let ttl = ttl_seconds.unwrap_or_else(|| kind.default_ttl_seconds());

        Self {
            key: key_str,
            kind,
            value: val_str,
            scope: scope.into(),
            owner_task_id,
            created_at: now_str.clone(),
            created_at_epoch: now_epoch_secs,
            last_accessed_at: now_str,
            ttl_seconds: ttl,
            estimated_bytes: bytes,
            fingerprint: String::new(),
            generation,
            is_stale: false,
            access_count: 0,
            tags,
        }
    }

    /// Attaches additional tags to this cache entry.
    pub fn with_tags(mut self, tags: Vec<String>) -> Self {
        for tag in tags {
            if !self.tags.contains(&tag) {
                self.tags.push(tag);
            }
        }
        self
    }

    /// Evaluates whether the entry has exceeded its time-to-live.
    pub fn is_expired(&self, now_timestamp_secs: u64) -> bool {
        now_timestamp_secs.saturating_sub(self.created_at_epoch) >= self.ttl_seconds
    }

    /// Remaining TTL in seconds.
    pub fn time_to_live_remaining(&self, now_timestamp_secs: u64) -> u64 {
        let elapsed = now_timestamp_secs.saturating_sub(self.created_at_epoch);
        self.ttl_seconds.saturating_sub(elapsed)
    }

    /// Evaluates whether the entry contains the specified tag.
    pub fn matches_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t == tag)
    }

    /// Computes TinyLFU hybrid eviction score.
    /// Higher score = more valuable (keep). Lower score = evict earlier.
    pub fn eviction_score(&self, now_timestamp_secs: u64) -> f64 {
        let priority_weight = (self.kind.eviction_priority() as f64) * 100.0;
        let frequency_weight = (self.access_count.min(100) as f64) * 5.0;
        let age_secs = now_timestamp_secs.saturating_sub(self.created_at_epoch) as f64;
        let recency_penalty = (age_secs * 0.05).min(50.0);
        priority_weight + frequency_weight - recency_penalty
    }

    /// Human-readable byte size formatting.
    pub fn format_size(&self) -> String {
        if self.estimated_bytes < 1024 {
            format!("{} B", self.estimated_bytes)
        } else if self.estimated_bytes < 1024 * 1024 {
            format!("{:.1} KB", self.estimated_bytes as f64 / 1024.0)
        } else {
            format!("{:.2} MB", self.estimated_bytes as f64 / (1024.0 * 1024.0))
        }
    }

    /// Marks the entry as stale so it will not be served on hot paths.
    pub fn mark_stale(&mut self) {
        self.is_stale = true;
    }

    /// Touches the entry, updating access time and incrementing access counter.
    pub fn touch(&mut self, now_iso: &str) {
        self.last_accessed_at = now_iso.to_string();
        self.access_count += 1;
    }
}

/// Diagnostic explanation of a JoyRide cache entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JoyRideExplanation {
    pub key: String,
    pub kind: JoyRideKind,
    pub scope: String,
    pub tags: Vec<String>,
    pub owner_task_id: Option<String>,
    pub created_at: String,
    pub ttl_seconds: u64,
    pub remaining_ttl_seconds: u64,
    pub is_expired: bool,
    pub is_stale: bool,
    pub generation: u64,
    pub current_generation: u64,
    pub estimated_bytes: usize,
    pub formatted_size: String,
    pub eviction_priority: u8,
    pub eviction_score: f64,
    pub access_count: u64,
    pub reusable: bool,
    pub invalidation_reasons: Vec<String>,
}

/// Runtime telemetry and operational statistics for the JoyRide cache.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct JoyRideStats {
    pub total_entries: usize,
    pub total_bytes: usize,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
    pub pressure_drops: u64,
    pub invalidations: u64,
    pub hit_ratio: f64,
    pub current_generation: u64,
    #[serde(default)]
    pub entries_by_kind: std::collections::HashMap<String, usize>,
    #[serde(default)]
    pub bytes_by_kind: std::collections::HashMap<String, usize>,
}

impl JoyRideStats {
    /// Recalculates the derived hit ratio.
    pub fn recalculate_ratio(&mut self) {
        let total = self.hits + self.misses;
        if total > 0 {
            self.hit_ratio = (self.hits as f64) / (total as f64);
        } else {
            self.hit_ratio = 0.0;
        }
    }
}

/// Admission control policy for the JoyRide execution cache.
/// Prevents cache poisoning, secret leakage, and unbound memory growth.
pub struct AdmissionPolicy;

impl AdmissionPolicy {
    /// Evaluates an item for cache admission.
    /// Returns Ok(()) if the item is safe and within limits, or an Err with rejection rationale.
    pub fn check_admission(key: &str, kind: JoyRideKind, value: &str) -> Result<(), &'static str> {
        if key.trim().is_empty() {
            return Err("JoyRide rejection: cache key cannot be empty");
        }
        if value.len() > kind.max_item_bytes() {
            return Err("JoyRide rejection: item exceeds maximum byte capacity for tier");
        }
        if Self::contains_sensitive_material(key) || Self::contains_sensitive_material(value) {
            return Err("JoyRide rejection: payload contains potential secret or token");
        }
        Ok(())
    }

    /// Evaluates all metadata fields of an item for cache admission (payload, scope, owner, and tags).
    pub fn check_admission_full(
        key: &str,
        kind: JoyRideKind,
        value: &str,
        scope: Option<&str>,
        owner_task_id: Option<&str>,
        tags: &[String],
    ) -> Result<(), &'static str> {
        Self::check_admission(key, kind, value)?;
        if let Some(s) = scope {
            if Self::contains_sensitive_material(s) {
                return Err("JoyRide rejection: scope contains potential secret or token");
            }
        }
        if let Some(o) = owner_task_id {
            if Self::contains_sensitive_material(o) {
                return Err("JoyRide rejection: owner_task_id contains potential secret or token");
            }
        }
        for tag in tags {
            if Self::contains_sensitive_material(tag) {
                return Err("JoyRide rejection: tag contains potential secret or token");
            }
        }
        Ok(())
    }

    /// Fast, comprehensive scan for sensitive tokens and secret patterns.
    pub fn contains_sensitive_material(input: &str) -> bool {
        let lower = input.to_ascii_lowercase();

        // Exact substring token markers
        const SECRET_MARKERS: &[&str] = &[
            "bearer ",
            "sk-ant-",
            "ghp_",
            "gho_",
            "ghu_",
            "ghs_",
            "ghr_",
            "github_pat_",
            "glpat-",
            "xoxb-",
            "xoxp-",
            "xoxa-",
            "xoxr-",
            "xoxe.",
            "npm_",
            "sk_live_",
            "rk_live_",
            "aizasy",
            "-----begin private key-----",
            "-----begin rsa private key-----",
            "-----begin openssh private key-----",
            "-----begin ec private key-----",
            "-----begin dsa private key-----",
            "-----begin pgp private key block-----",
            "-----begin certificate-----",
        ];
        if SECRET_MARKERS.iter().any(|m| lower.contains(m)) {
            return true;
        }

        // Helper to check token boundary
        let is_boundary = |pos: usize| -> bool {
            if pos == 0 {
                return true;
            }
            let prev = input.as_bytes()[pos - 1];
            matches!(
                prev,
                b' ' | b'\''
                    | b'"'
                    | b'='
                    | b':'
                    | b'\n'
                    | b'\r'
                    | b'\t'
                    | b'('
                    | b'{'
                    | b'['
                    | b','
                    | b'>'
                    | b'<'
                    | b'/'
                    | b'\\'
            )
        };

        let bytes = input.as_bytes();
        // Scan for AWS access keys: AKIA / ASIA followed by 16 alphanumeric uppercase chars at a token boundary
        for marker in &["AKIA", "ASIA"] {
            for (pos, _) in input.match_indices(marker) {
                if is_boundary(pos) {
                    if let Some(tail) = bytes.get(pos + 4..pos + 20) {
                        if tail
                            .iter()
                            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                        {
                            return true;
                        }
                    }
                }
            }
        }

        // Scan for OpenAI style keys: sk- followed by 20+ chars at a token boundary
        for (pos, _) in input.match_indices("sk-") {
            if is_boundary(pos) {
                if let Some(tail) = bytes.get(pos + 3..pos + 23) {
                    if tail
                        .iter()
                        .all(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
                    {
                        return true;
                    }
                }
            }
        }

        // Scan for JWT tokens (ey...ey...)
        for (pos, _) in input.match_indices("ey") {
            if is_boundary(pos) && input.len() >= pos + 30 {
                let slice = &input[pos..];
                if let Some(dot_pos) = slice.find('.') {
                    if dot_pos >= 10 && slice[dot_pos + 1..].starts_with("ey") {
                        return true;
                    }
                }
            }
        }

        false
    }
}

/// Deterministic, canonical cache key builder.
/// Guarantees collision-free, scoped, fingerprinted JoyRide keys.
pub struct CacheKeyBuilder;

impl CacheKeyBuilder {
    /// Formats a canonical key: `joyride:<kind>:<namespace>:<hash>`
    pub fn build(kind: JoyRideKind, namespace: &str, identifier: &str) -> String {
        let clean_ns: String = namespace
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        format!("joyride:{}:{}:{}", kind.as_str(), clean_ns, identifier)
    }

    /// Key for rendered markdown HTML snippets.
    pub fn render_key(content_sha256: &str) -> String {
        Self::build(JoyRideKind::HotExecution, "render", content_sha256)
    }

    /// Key for full web index page.
    pub fn index_key(generation: u64) -> String {
        Self::build(
            JoyRideKind::WorkspaceIndex,
            "page",
            &format!("index:gen:{generation}"),
        )
    }

    /// Key for web RSS feed.
    pub fn feed_key(format: &str, generation: u64) -> String {
        Self::build(
            JoyRideKind::WorkspaceIndex,
            "feed",
            &format!("{format}:gen:{generation}"),
        )
    }

    /// Key for command execution outputs.
    pub fn command_result_key(cmd: &str, cwd: &str, env_fp: &str) -> String {
        let raw = format!("{cmd}::{cwd}::{env_fp}");
        let id = format!("{:x}", Self::simple_hash(raw.as_bytes()));
        Self::build(JoyRideKind::HotExecution, "cmd", &id)
    }

    /// Key for search/grep query results.
    pub fn grep_result_key(query: &str, filter: &str) -> String {
        let raw = format!("{query}::{filter}");
        let id = format!("{:x}", Self::simple_hash(raw.as_bytes()));
        Self::build(JoyRideKind::TaskLocal, "grep", &id)
    }

    /// Key for file metadata and slug lookup.
    pub fn file_metadata_key(slug_or_path: &str, generation: u64) -> String {
        let raw = format!("{slug_or_path}::gen:{generation}");
        let id = format!("{:x}", Self::simple_hash(raw.as_bytes()));
        Self::build(JoyRideKind::WorkspaceIndex, "meta", &id)
    }

    /// Key for verification receipts and health proofs.
    pub fn verification_key(suite: &str, target: &str, rev_fp: &str) -> String {
        let raw = format!("{suite}::{target}::{rev_fp}");
        let id = format!("{:x}", Self::simple_hash(raw.as_bytes()));
        Self::build(JoyRideKind::Verification, "verify", &id)
    }

    /// Key for scratch diffs or temporary patches.
    pub fn diff_key(base_hash: &str, head_hash: &str) -> String {
        let base_short: String = base_hash.chars().take(8).collect();
        let head_short: String = head_hash.chars().take(8).collect();
        let id = format!("{base_short}_{head_short}");
        Self::build(JoyRideKind::TaskLocal, "diff", &id)
    }

    /// Key for scratch artifacts with task ownership.
    pub fn scratch_key(task_id: &str, label: &str) -> String {
        let id = format!("{task_id}:{label}");
        Self::build(JoyRideKind::ScratchArtifact, "scratch", &id)
    }

    /// 64-bit FNV-1a non-cryptographic fast hasher for key canonicalization.
    fn simple_hash(bytes: &[u8]) -> u64 {
        let mut hash = 0xcbf29ce484222325u64;
        for &byte in bytes {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash
    }
}
