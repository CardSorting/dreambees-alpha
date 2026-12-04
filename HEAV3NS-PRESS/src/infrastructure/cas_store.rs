// [LAYER: INFRASTRUCTURE]
//! Concrete Content-Addressable Storage (CAS) on local filesystem.
//! Implements ICasStorage with sharded directory paths, atomic writes, and SHA-256 bitrot verification.

use std::fs;
use std::path::{Path, PathBuf};

use crate::domain::interfaces::ICasStorage;
use crate::plumbing::hash::{sha256_digest, verify_hash};

pub struct CasStore {
    root_dir: PathBuf,
}

impl CasStore {
    /// Creates or opens a CAS store rooted at `root_dir`.
    pub fn new<P: AsRef<Path>>(root_dir: P) -> Result<Self, String> {
        let p = root_dir.as_ref().to_path_buf();
        fs::create_dir_all(&p).map_err(|e| format!("Failed to create CAS root dir {p:?}: {e}"))?;
        Ok(Self { root_dir: p })
    }

    /// Validates whether a hash string is a valid 64-character lowercase hex digest.
    pub fn is_valid_hash(hash: &str) -> bool {
        hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit())
    }

    /// Computes the sharded path for a given SHA-256 hex digest: `cas/ab/cd/<hash>`
    fn sharded_path(&self, hash: &str) -> PathBuf {
        if !Self::is_valid_hash(hash) {
            return self.root_dir.join(".invalid").join("invalid_blob");
        }
        let lower = hash.to_ascii_lowercase();
        let (prefix1, rest) = lower.split_at(2);
        let (prefix2, _) = rest.split_at(2);
        self.root_dir.join(prefix1).join(prefix2).join(&lower)
    }
}

impl ICasStorage for CasStore {
    fn put_blob(&mut self, data: &[u8]) -> Result<String, String> {
        let hash = sha256_digest(data);
        let target_path = self.sharded_path(&hash);

        if target_path.exists() {
            // Already stored; verify integrity
            if self.verify_blob_integrity(&hash)? {
                return Ok(hash);
            }
        }

        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create parent dir {parent:?}: {e}"))?;
        }

        // Write to temp file in parent dir then atomic rename
        let temp_path = target_path.with_extension(format!(
            "tmp_{}_{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        fs::write(&temp_path, data)
            .map_err(|e| format!("Failed to write CAS temp file {temp_path:?}: {e}"))?;

        fs::rename(&temp_path, &target_path)
            .map_err(|e| format!("Failed to rename CAS blob to {target_path:?}: {e}"))?;

        Ok(hash)
    }

    fn get_blob(&self, hash: &str) -> Result<Option<Vec<u8>>, String> {
        if !Self::is_valid_hash(hash) {
            return Ok(None);
        }
        let path = self.sharded_path(hash);
        if !path.exists() {
            return Ok(None);
        }

        let bytes =
            fs::read(&path).map_err(|e| format!("Failed to read CAS blob at {path:?}: {e}"))?;

        if !verify_hash(&bytes, hash) {
            return Err(format!(
                "Bitrot/corruption detected in CAS blob {:?} (expected {}, computed {})",
                path,
                hash,
                sha256_digest(&bytes)
            ));
        }

        Ok(Some(bytes))
    }

    fn has_blob(&self, hash: &str) -> bool {
        if !Self::is_valid_hash(hash) {
            return false;
        }
        self.sharded_path(hash).exists()
    }

    fn verify_blob_integrity(&self, hash: &str) -> Result<bool, String> {
        if !Self::is_valid_hash(hash) {
            return Ok(false);
        }
        let path = self.sharded_path(hash);
        if !path.exists() {
            return Ok(false);
        }
        let bytes = fs::read(&path)
            .map_err(|e| format!("Failed to read CAS blob for verification {path:?}: {e}"))?;
        Ok(verify_hash(&bytes, hash))
    }

    fn list_blobs(&self) -> Result<Vec<String>, String> {
        let mut hashes = Vec::new();
        if !self.root_dir.exists() {
            return Ok(hashes);
        }

        fn walk(dir: &Path, acc: &mut Vec<String>) -> Result<(), String> {
            let entries =
                fs::read_dir(dir).map_err(|e| format!("Failed to read directory {dir:?}: {e}"))?;
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    walk(&p, acc)?;
                } else if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    if name.len() == 64 && !name.contains(".tmp") {
                        acc.push(name.to_string());
                    }
                }
            }
            Ok(())
        }

        walk(&self.root_dir, &mut hashes)?;
        Ok(hashes)
    }

    fn delete_blob(&mut self, hash: &str) -> Result<bool, String> {
        if !Self::is_valid_hash(hash) {
            return Ok(false);
        }
        let path = self.sharded_path(hash);
        if path.exists() {
            fs::remove_file(&path)
                .map_err(|e| format!("Failed to delete CAS blob {path:?}: {e}"))?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn total_bytes(&self) -> u64 {
        let mut total = 0u64;
        let _ = Self::walk_size(&self.root_dir, &mut total);
        total
    }

    fn audit_all_blobs(&self) -> Result<Vec<String>, String> {
        let mut corrupt = Vec::new();
        let blobs = self.list_blobs()?;
        for hash in blobs {
            match self.verify_blob_integrity(&hash) {
                Ok(true) => {}
                _ => corrupt.push(hash),
            }
        }
        Ok(corrupt)
    }
}

impl CasStore {
    fn walk_size(dir: &Path, acc: &mut u64) -> std::io::Result<()> {
        if !dir.exists() {
            return Ok(());
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let p = entry.path();
            if p.is_dir() {
                Self::walk_size(&p, acc)?;
            } else if p.is_file() {
                *acc += entry.metadata()?.len();
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_cas_put_get_verify() {
        let dir = tempdir().unwrap();
        let mut cas = CasStore::new(dir.path()).unwrap();

        let data = b"Hello, CAS world!";
        let hash = cas.put_blob(data).unwrap();
        assert!(cas.has_blob(&hash));
        assert!(cas.verify_blob_integrity(&hash).unwrap());

        let retrieved = cas.get_blob(&hash).unwrap().expect("Blob must exist");
        assert_eq!(retrieved, data);

        let all = cas.list_blobs().unwrap();
        assert_eq!(all, vec![hash.clone()]);
        assert_eq!(cas.total_bytes(), data.len() as u64);

        assert!(cas.delete_blob(&hash).unwrap());
        assert!(!cas.has_blob(&hash));
    }

    #[test]
    fn test_cas_path_traversal_rejection() {
        let dir = tempdir().unwrap();
        let mut cas = CasStore::new(dir.path()).unwrap();

        // Attempts to read outside CAS via path traversal
        assert_eq!(cas.get_blob("../../etc/passwd").unwrap(), None);
        assert!(!cas.has_blob("../../etc/passwd"));
        assert!(!cas.verify_blob_integrity("../../etc/passwd").unwrap());
        assert!(!cas.delete_blob("../../etc/passwd").unwrap());
    }
}
