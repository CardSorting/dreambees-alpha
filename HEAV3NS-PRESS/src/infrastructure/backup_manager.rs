// [LAYER: INFRASTRUCTURE]
//! Cryptographically Verified Backup Manager.
//! Implements IBackupEngine by creating atomic backup archives with SHA-256 Merkle manifests.

use std::fs;
use std::path::{Path, PathBuf};

use crate::domain::interfaces::{BackupManifest, BackupSummary, ContentItem, IBackupEngine};
use crate::plumbing::hash::{compute_merkle_root, sha256_digest, verify_hash};

pub struct BackupManager {
    backups_dir: PathBuf,
}

impl BackupManager {
    pub fn new<P: AsRef<Path>>(backups_dir: P) -> Result<Self, String> {
        let p = backups_dir.as_ref().to_path_buf();
        fs::create_dir_all(&p).map_err(|e| format!("Failed to create backups dir {p:?}: {e}"))?;
        Ok(Self { backups_dir: p })
    }

    /// Checks whether an ID string is safe to use in filesystem paths.
    pub fn is_safe_backup_id(id: &str) -> bool {
        !id.is_empty()
            && id.len() <= 128
            && !id.starts_with('.')
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    }

    fn backup_dir_for(&self, id: &str) -> PathBuf {
        if !Self::is_safe_backup_id(id) {
            return self.backups_dir.join(".invalid_backup_id");
        }
        self.backups_dir.join(id)
    }
}

impl IBackupEngine for BackupManager {
    fn create_backup(
        &mut self,
        manifest: &BackupManifest,
        items: &[ContentItem],
        _blobs: &[String],
    ) -> Result<String, String> {
        if !Self::is_safe_backup_id(&manifest.backup_id) {
            return Err(format!(
                "Invalid backup ID '{}': contains illegal characters or path traversal",
                manifest.backup_id
            ));
        }
        let bkp_dir = self.backup_dir_for(&manifest.backup_id);
        let temp_dir = self.backups_dir.join(format!(
            ".tmp_{}_{}",
            manifest.backup_id,
            uuid::Uuid::new_v4()
        ));

        fs::create_dir_all(&temp_dir)
            .map_err(|e| format!("Failed to create temporary backup dir {temp_dir:?}: {e}"))?;

        // 1. Write items.json
        let items_path = temp_dir.join("items.json");
        let items_json = serde_json::to_string_pretty(items)
            .map_err(|e| format!("Failed to serialize backup items: {e}"))?;
        fs::write(&items_path, &items_json)
            .map_err(|e| format!("Failed to write backup items: {e}"))?;

        // 2. Prepare file hashes
        let items_hash = sha256_digest(items_json.as_bytes());
        let file_hashes = vec![("items.json".to_string(), items_hash.clone())];

        // 3. Compute Merkle root
        let leaf_hashes = vec![items_hash];
        let merkle_root = compute_merkle_root(&leaf_hashes);

        let final_manifest = BackupManifest {
            backup_id: manifest.backup_id.clone(),
            created_at: manifest.created_at,
            item_count: items.len(),
            revision_count: manifest.revision_count,
            cas_blob_count: manifest.cas_blob_count,
            merkle_root,
            file_hashes: file_hashes.clone(),
            engine_version: "1.0.0".to_string(),
        };

        let manifest_path = temp_dir.join("manifest.json");
        let manifest_json = serde_json::to_string_pretty(&final_manifest)
            .map_err(|e| format!("Failed to serialize backup manifest: {e}"))?;
        fs::write(&manifest_path, manifest_json)
            .map_err(|e| format!("Failed to write backup manifest: {e}"))?;

        // 4. Atomically rename into place
        fs::rename(&temp_dir, &bkp_dir)
            .map_err(|e| format!("Failed to finalize backup {bkp_dir:?}: {e}"))?;

        // 5. Verify the created backup immediately
        if !self.verify_backup(&manifest.backup_id)? {
            let _ = fs::remove_dir_all(&bkp_dir);
            return Err("Created backup failed immediate post-creation verification".to_string());
        }

        Ok(manifest.backup_id.clone())
    }

    fn verify_backup(&self, backup_id: &str) -> Result<bool, String> {
        if !Self::is_safe_backup_id(backup_id) {
            return Ok(false);
        }
        let bkp_dir = self.backup_dir_for(backup_id);
        if !bkp_dir.exists() {
            return Ok(false);
        }

        let manifest_path = bkp_dir.join("manifest.json");
        if !manifest_path.exists() {
            return Ok(false);
        }

        let manifest_data = match fs::read_to_string(&manifest_path) {
            Ok(d) => d,
            Err(_) => return Ok(false),
        };
        let manifest: BackupManifest = match serde_json::from_str(&manifest_data) {
            Ok(m) => m,
            Err(_) => return Ok(false),
        };

        if !manifest.file_hashes.iter().any(|(p, _)| p == "items.json") {
            return Ok(false);
        }

        let mut actual_leaf_hashes = Vec::new();

        for (rel_path, expected_hash) in &manifest.file_hashes {
            if rel_path.contains("..") || rel_path.starts_with('/') || rel_path.starts_with('\\') {
                return Ok(false);
            }
            let file_path = bkp_dir.join(rel_path);
            if !file_path.exists() {
                return Ok(false);
            }
            let bytes = fs::read(&file_path)
                .map_err(|e| format!("Failed to read backup file {file_path:?}: {e}"))?;
            if !verify_hash(&bytes, expected_hash) {
                return Ok(false);
            }
            actual_leaf_hashes.push(expected_hash.clone());
        }

        let computed_root = compute_merkle_root(&actual_leaf_hashes);
        Ok(computed_root == manifest.merkle_root)
    }

    fn restore_backup(&mut self, backup_id: &str) -> Result<Vec<ContentItem>, String> {
        if !Self::is_safe_backup_id(backup_id) {
            return Err(format!(
                "Invalid backup ID '{backup_id}': unsafe characters"
            ));
        }
        if !self.verify_backup(backup_id)? {
            return Err(format!(
                "Cannot restore corrupted backup '{backup_id}': verification failed"
            ));
        }

        let bkp_dir = self.backup_dir_for(backup_id);
        let items_path = bkp_dir.join("items.json");
        let data = fs::read_to_string(&items_path)
            .map_err(|e| format!("Failed to read {items_path:?}: {e}"))?;

        let items: Vec<ContentItem> = serde_json::from_str(&data)
            .map_err(|e| format!("Failed to parse restored items: {e}"))?;

        Ok(items)
    }

    fn list_backups(&self) -> Result<Vec<BackupSummary>, String> {
        let mut summaries = Vec::new();
        if !self.backups_dir.exists() {
            return Ok(summaries);
        }

        for entry in fs::read_dir(&self.backups_dir)
            .map_err(|e| format!("Failed to read backups dir: {e}"))?
        {
            let entry = entry.map_err(|e| format!("Entry error: {e}"))?;
            let path = entry.path();
            if path.is_dir() {
                let id = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_string();
                if id.starts_with(".tmp") {
                    continue;
                }

                let manifest_path = path.join("manifest.json");
                if manifest_path.exists() {
                    if let Ok(manifest_data) = fs::read_to_string(&manifest_path) {
                        if let Ok(manifest) = serde_json::from_str::<BackupManifest>(&manifest_data)
                        {
                            let verified = self.verify_backup(&id).unwrap_or(false);
                            let mut size = 0u64;
                            if let Ok(meta) = fs::metadata(path.join("items.json")) {
                                size += meta.len();
                            }
                            summaries.push(BackupSummary {
                                backup_id: id,
                                created_at: manifest.created_at,
                                item_count: manifest.item_count,
                                size_bytes: size,
                                verified,
                            });
                        }
                    }
                }
            }
        }

        // Sort newest first
        summaries.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(summaries)
    }

    fn prune_backups(&mut self, max_retain: usize) -> Result<usize, String> {
        let backups = self.list_backups()?;
        let effective_retain = max_retain.max(1);
        if backups.len() <= effective_retain {
            return Ok(0);
        }

        // Partition newest-first into verified vs unverified so unverified backups are pruned first
        // and at least one surviving verified backup is always retained.
        let mut verified: Vec<_> = backups.iter().filter(|b| b.verified).collect();
        let unverified: Vec<_> = backups.iter().filter(|b| !b.verified).collect();

        let keep_verified = if verified.is_empty() {
            0
        } else {
            effective_retain.min(verified.len()).max(1)
        };
        let keep_unverified = effective_retain.saturating_sub(keep_verified);

        let mut pruned = 0;
        for bkp in verified
            .drain(keep_verified..)
            .chain(unverified.into_iter().skip(keep_unverified))
        {
            let path = self.backup_dir_for(&bkp.backup_id);
            if path.exists() {
                let _ = fs::remove_dir_all(&path);
                pruned += 1;
            }
        }

        Ok(pruned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_backup_create_verify_restore() {
        let dir = tempdir().unwrap();
        let mut mgr = BackupManager::new(dir.path()).unwrap();

        let item = ContentItem::new("test-slug", "Test Post", "Content", "Author").unwrap();
        let manifest = BackupManifest::new(1, 0, 0, &[], Vec::new());

        let bkp_id = mgr
            .create_backup(&manifest, &[item.clone()], &[])
            .expect("Must create backup");
        assert!(mgr.verify_backup(&bkp_id).unwrap());

        let restored = mgr.restore_backup(&bkp_id).expect("Must restore backup");
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].slug, "test-slug");

        let list = mgr.list_backups().unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].verified);
    }
}
