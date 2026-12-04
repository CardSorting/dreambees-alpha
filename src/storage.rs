// [LAYER: INFRASTRUCTURE]
//! R2 Object Store abstraction with strong read-after-write consistency,
//! conditional write semantics (`put_if_absent`), and atomic on-disk persistence.

use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use crate::domain::FabricError;
use crate::infrastructure::r2_coherence::{
    acquire_lock_at, atomic_write_file, write_new_file_exclusive, DiskFileLock,
};
use crate::plumbing::sync::SharedState;

#[derive(Clone, Default)]
pub struct R2ObjectStore {
    pub(crate) objects: SharedState<HashMap<String, Vec<u8>>>,
    pub(crate) cache_bytes: Arc<AtomicUsize>,
    pub(crate) root_dir: Option<PathBuf>,
}

impl R2ObjectStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open(root_dir: impl Into<PathBuf>) -> Result<Self, FabricError> {
        let dir = root_dir.into();
        fs::create_dir_all(&dir)
            .map_err(|e| FabricError::BadRequest(format!("failed to create R2 directory: {e}")))?;
        let mut loaded = HashMap::new();
        let mut loaded_bytes = 0usize;
        Self::load_dir_recursive(&dir, &dir, &mut loaded, &mut loaded_bytes)?;
        Ok(Self {
            objects: SharedState::new(loaded),
            cache_bytes: Arc::new(AtomicUsize::new(loaded_bytes)),
            root_dir: Some(dir),
        })
    }

    pub fn root_dir(&self) -> Option<&Path> {
        self.root_dir.as_deref()
    }

    fn load_dir_recursive(
        base: &Path,
        current: &Path,
        out: &mut HashMap<String, Vec<u8>>,
        total_bytes: &mut usize,
    ) -> Result<(), FabricError> {
        let entries = fs::read_dir(current)
            .map_err(|e| FabricError::Internal(format!("failed to read R2 dir: {e}")))?;
        for entry in entries {
            let entry = entry
                .map_err(|e| FabricError::Internal(format!("failed to read R2 entry: {e}")))?;
            let path = entry.path();
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if name.starts_with('.') || name.ends_with(".lock") {
                    continue;
                }
            }
            if path.is_dir() {
                Self::load_dir_recursive(base, &path, out, total_bytes)?;
            } else if path.is_file() {
                let rel = path
                    .strip_prefix(base)
                    .map_err(|e| FabricError::Internal(format!("invalid R2 path: {e}")))?;
                let key = rel.to_string_lossy().replace('\\', "/");
                let bytes = fs::read(&path)
                    .map_err(|e| FabricError::Internal(format!("failed to read R2 object: {e}")))?;
                *total_bytes += bytes.len();
                out.insert(key, bytes);
            }
        }
        Ok(())
    }

    fn validate_key(key: &str) -> Result<PathBuf, FabricError> {
        if key.trim().is_empty() || key.len() > 512 {
            return Err(FabricError::BadRequest(
                "R2 key must be 1..=512 characters".to_string(),
            ));
        }
        if key.bytes().any(|b| b == 0 || b < 0x20) {
            return Err(FabricError::BadRequest(
                "R2 key contains invalid control characters".to_string(),
            ));
        }
        let mut rel = PathBuf::new();
        for comp in Path::new(key).components() {
            match comp {
                Component::Normal(seg) => rel.push(seg),
                _ => {
                    return Err(FabricError::BadRequest(format!(
                        "invalid R2 key path traversal: {key}"
                    )))
                }
            }
        }
        Ok(rel)
    }

    pub fn put_bytes(&self, key: &str, bytes: &[u8]) -> Result<(), FabricError> {
        let rel = Self::validate_key(key)?;
        if let Some(ref root) = self.root_dir {
            atomic_write_file(&root.join(&rel), bytes)?;
        }
        let mut map = self.objects.write();
        let prev_len = map.get(key).map(|v| v.len()).unwrap_or(0);
        map.insert(key.to_string(), bytes.to_vec());
        if bytes.len() >= prev_len {
            self.cache_bytes
                .fetch_add(bytes.len() - prev_len, Ordering::Relaxed);
        } else {
            self.cache_bytes
                .fetch_sub(prev_len - bytes.len(), Ordering::Relaxed);
        }
        Ok(())
    }

    pub fn put_if_absent(&self, key: &str, bytes: &[u8]) -> Result<bool, FabricError> {
        let rel = Self::validate_key(key)?;
        let mut map = self.objects.write();
        if map.contains_key(key) {
            return Ok(false);
        }
        if let Some(ref root) = self.root_dir {
            match write_new_file_exclusive(&root.join(&rel), bytes) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(false),
                Err(e) => {
                    return Err(FabricError::Internal(format!(
                        "R2 put_if_absent failed: {e}"
                    )))
                }
            }
        }
        map.insert(key.to_string(), bytes.to_vec());
        self.cache_bytes.fetch_add(bytes.len(), Ordering::Relaxed);
        Ok(true)
    }

    pub fn get_bytes(&self, key: &str) -> Result<Option<Vec<u8>>, FabricError> {
        let rel = Self::validate_key(key)?;
        if let Some(found) = self.objects.read().get(key).cloned() {
            return Ok(Some(found));
        }
        if let Some(ref root) = self.root_dir {
            let full = root.join(&rel);
            if full.exists() {
                let bytes = fs::read(&full)
                    .map_err(|e| FabricError::Internal(format!("R2 read failed: {e}")))?;
                self.objects.write().insert(key.to_string(), bytes.clone());
                return Ok(Some(bytes));
            }
        }
        Ok(None)
    }

    pub fn delete_key(&self, key: &str) -> Result<bool, FabricError> {
        let rel = Self::validate_key(key)?;
        if let Some(ref root) = self.root_dir {
            let full = root.join(&rel);
            if full.exists() {
                fs::remove_file(&full)
                    .map_err(|e| FabricError::Internal(format!("R2 delete failed: {e}")))?;
            }
        }
        let removed = self.objects.write().remove(key);
        if let Some(prev) = removed {
            self.cache_bytes.fetch_sub(prev.len(), Ordering::Relaxed);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn list_prefix(&self, prefix: &str) -> Vec<String> {
        let mut keys: Vec<String> = self
            .objects
            .read()
            .keys()
            .filter(|k| k.starts_with(prefix))
            .cloned()
            .collect();
        keys.sort();
        keys
    }

    pub fn object_count(&self) -> usize {
        self.objects.read().len()
    }

    pub fn total_bytes(&self) -> usize {
        self.cache_bytes.load(Ordering::Relaxed)
    }

    pub fn acquire_disk_lock(
        &self,
        key: &str,
        timeout_ms: u64,
    ) -> Result<Option<DiskFileLock>, FabricError> {
        let rel = Self::validate_key(key)?;
        if let Some(ref root) = self.root_dir {
            Ok(Some(acquire_lock_at(&root.join(rel), timeout_ms)?))
        } else {
            Ok(None)
        }
    }
}
