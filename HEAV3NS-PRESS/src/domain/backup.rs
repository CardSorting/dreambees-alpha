// [LAYER: DOMAIN]
//! Self-Preserving Backup Manifests and Cryptographic Merkle Verification.
//! Pure Domain module with 0% I/O.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::plumbing::hash::compute_merkle_root;
use crate::plumbing::id::generate_id;
use crate::plumbing::time::now_utc;

/// Cryptographically verifiable manifest embedded in every backup archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    pub backup_id: String,
    pub created_at: DateTime<Utc>,
    pub item_count: usize,
    pub revision_count: usize,
    pub cas_blob_count: usize,
    pub merkle_root: String,
    pub file_hashes: Vec<(String, String)>, // (relative_file_path, sha256_hash)
    pub engine_version: String,
}

impl BackupManifest {
    /// Creates a new manifest with computed Merkle root across all content and media items.
    pub fn new(
        items_count: usize,
        revs_count: usize,
        cas_count: usize,
        content_hashes: &[String],
        file_hashes: Vec<(String, String)>,
    ) -> Self {
        let merkle_root = compute_merkle_root(content_hashes);
        Self {
            backup_id: generate_id("bkp"),
            created_at: now_utc(),
            item_count: items_count,
            revision_count: revs_count,
            cas_blob_count: cas_count,
            merkle_root,
            file_hashes,
            engine_version: "1.0.0".to_string(),
        }
    }

    /// Verifies that the internal file hashes match the computed Merkle root.
    pub fn verify_manifest_merkle(&self, leaf_hashes: &[String]) -> bool {
        let computed = compute_merkle_root(leaf_hashes);
        computed == self.merkle_root
    }
}

/// Metadata summary of a backup for listing and lifecycle pruning.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupSummary {
    pub backup_id: String,
    pub created_at: DateTime<Utc>,
    pub item_count: usize,
    pub size_bytes: u64,
    pub verified: bool,
}
