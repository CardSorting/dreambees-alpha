// [LAYER: INFRASTRUCTURE]
//! R2 Object Store abstraction with strong read-after-write consistency,
//! conditional write semantics (`put_if_absent`), atomic on-disk persistence,
//! and lazy metadata indexing with a bounded in-memory byte cache so disk-backed
//! corpora never cause OOM spikes on open or export.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use crate::domain::FabricError;
use crate::infrastructure::r2_coherence::{
    acquire_lock_at, atomic_write_file, fsync_dir, write_new_file_exclusive, DiskFileLock,
};
use crate::plumbing::sync::SharedState;

/// Default maximum bytes kept in RAM for disk-backed R2 object reads/writes (64 MiB).
const DEFAULT_R2_CACHE_MAX_BYTES: usize = 64 * 1024 * 1024;

fn configured_r2_cache_max_bytes() -> usize {
    std::env::var("DREAMBEES_R2_CACHE_MB")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .map(|mb| mb.saturating_mul(1024 * 1024))
        .unwrap_or(DEFAULT_R2_CACHE_MAX_BYTES)
}

#[derive(Default)]
struct BoundedByteCache {
    entries: HashMap<String, Vec<u8>>,
    order: VecDeque<String>,
    bytes: usize,
    max_bytes: usize,
}

impl BoundedByteCache {
    fn new(max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            bytes: 0,
            max_bytes,
        }
    }

    fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.entries.get(key).cloned()
    }

    fn insert(&mut self, key: String, value: Vec<u8>) {
        if let Some(prev) = self.entries.remove(&key) {
            self.bytes = self.bytes.saturating_sub(prev.len());
        }
        if self.max_bytes == 0 || value.len() > self.max_bytes {
            return;
        }
        while self.bytes.saturating_add(value.len()) > self.max_bytes {
            let Some(evict_key) = self.order.pop_front() else {
                break;
            };
            if let Some(removed) = self.entries.remove(&evict_key) {
                self.bytes = self.bytes.saturating_sub(removed.len());
            }
        }
        self.bytes = self.bytes.saturating_add(value.len());
        self.order.push_back(key.clone());
        self.entries.insert(key, value);
    }

    fn remove(&mut self, key: &str) {
        if let Some(prev) = self.entries.remove(key) {
            self.bytes = self.bytes.saturating_sub(prev.len());
        }
    }
}

#[derive(Clone)]
pub struct R2ObjectStore {
    /// Used as the full authoritative store when `root_dir.is_none()` (in-memory mode).
    pub(crate) objects: SharedState<HashMap<String, Vec<u8>>>,
    /// Lightweight `key -> byte_size` index when disk-backed (`root_dir.is_some()`),
    /// avoiding eager `fs::read` of gigabytes of shards on `open()`.
    disk_index: SharedState<HashMap<String, usize>>,
    /// Bounded RAM cache for disk-backed mode.
    disk_cache: SharedState<BoundedByteCache>,
    pub(crate) cache_bytes: Arc<AtomicUsize>,
    pub(crate) root_dir: Option<PathBuf>,
}

impl Default for R2ObjectStore {
    fn default() -> Self {
        Self {
            objects: SharedState::default(),
            disk_index: SharedState::default(),
            disk_cache: SharedState::new(BoundedByteCache::new(configured_r2_cache_max_bytes())),
            cache_bytes: Arc::new(AtomicUsize::new(0)),
            root_dir: None,
        }
    }
}

impl R2ObjectStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open(root_dir: impl Into<PathBuf>) -> Result<Self, FabricError> {
        Self::open_with_cache_limit(root_dir, configured_r2_cache_max_bytes())
    }

    pub fn open_with_cache_limit(
        root_dir: impl Into<PathBuf>,
        max_cache_bytes: usize,
    ) -> Result<Self, FabricError> {
        let dir = root_dir.into();
        fs::create_dir_all(&dir)
            .map_err(|e| FabricError::BadRequest(format!("failed to create R2 directory: {e}")))?;
        let mut index = HashMap::new();
        let mut total_bytes = 0usize;
        Self::index_dir_recursive(&dir, &dir, &mut index, &mut total_bytes)?;
        Ok(Self {
            objects: SharedState::default(),
            disk_index: SharedState::new(index),
            disk_cache: SharedState::new(BoundedByteCache::new(max_cache_bytes)),
            cache_bytes: Arc::new(AtomicUsize::new(total_bytes)),
            root_dir: Some(dir),
        })
    }

    pub fn root_dir(&self) -> Option<&Path> {
        self.root_dir.as_deref()
    }

    /// Walks the R2 root directory reading ONLY filesystem metadata (zero file payload reads)
    /// so opening a multi-gigabyte corpus consumes O(num_keys) bytes instead of O(total_bytes).
    fn index_dir_recursive(
        base: &Path,
        current: &Path,
        index: &mut HashMap<String, usize>,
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
            let meta = entry
                .metadata()
                .map_err(|e| FabricError::Internal(format!("failed to stat R2 entry: {e}")))?;
            if meta.is_dir() {
                Self::index_dir_recursive(base, &path, index, total_bytes)?;
            } else if meta.is_file() {
                let rel = path
                    .strip_prefix(base)
                    .map_err(|e| FabricError::Internal(format!("invalid R2 path: {e}")))?;
                let key = rel.to_string_lossy().replace('\\', "/");
                let size = meta.len() as usize;
                *total_bytes = total_bytes.saturating_add(size);
                index.insert(key, size);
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

    fn update_total_bytes(&self, prev_len: usize, new_len: usize) {
        if new_len >= prev_len {
            self.cache_bytes
                .fetch_add(new_len - prev_len, Ordering::Relaxed);
        } else {
            self.cache_bytes
                .fetch_sub(prev_len - new_len, Ordering::Relaxed);
        }
    }

    pub fn put_bytes(&self, key: &str, bytes: &[u8]) -> Result<(), FabricError> {
        let rel = Self::validate_key(key)?;
        if let Some(ref root) = self.root_dir {
            atomic_write_file(&root.join(&rel), bytes)?;
            let mut idx = self.disk_index.write();
            let prev_len = idx.insert(key.to_string(), bytes.len()).unwrap_or(0);
            self.update_total_bytes(prev_len, bytes.len());
            drop(idx);
            self.disk_cache
                .write()
                .insert(key.to_string(), bytes.to_vec());
            return Ok(());
        }
        let mut map = self.objects.write();
        let prev_len = map.get(key).map(|v| v.len()).unwrap_or(0);
        map.insert(key.to_string(), bytes.to_vec());
        self.update_total_bytes(prev_len, bytes.len());
        Ok(())
    }

    pub fn put_if_absent(&self, key: &str, bytes: &[u8]) -> Result<bool, FabricError> {
        let rel = Self::validate_key(key)?;
        if let Some(ref root) = self.root_dir {
            let mut idx = self.disk_index.write();
            if idx.contains_key(key) {
                return Ok(false);
            }
            match write_new_file_exclusive(&root.join(&rel), bytes) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if let Ok(meta) = fs::metadata(root.join(&rel)) {
                        let sz = meta.len() as usize;
                        idx.insert(key.to_string(), sz);
                        self.cache_bytes.fetch_add(sz, Ordering::Relaxed);
                    }
                    return Ok(false);
                }
                Err(e) => {
                    return Err(FabricError::Internal(format!(
                        "R2 put_if_absent failed: {e}"
                    )))
                }
            }
            idx.insert(key.to_string(), bytes.len());
            self.cache_bytes.fetch_add(bytes.len(), Ordering::Relaxed);
            drop(idx);
            self.disk_cache
                .write()
                .insert(key.to_string(), bytes.to_vec());
            return Ok(true);
        }
        let mut map = self.objects.write();
        if map.contains_key(key) {
            return Ok(false);
        }
        map.insert(key.to_string(), bytes.to_vec());
        self.cache_bytes.fetch_add(bytes.len(), Ordering::Relaxed);
        Ok(true)
    }

    pub fn get_bytes(&self, key: &str) -> Result<Option<Vec<u8>>, FabricError> {
        let rel = Self::validate_key(key)?;
        if let Some(ref root) = self.root_dir {
            if let Some(cached) = self.disk_cache.read().get(key) {
                return Ok(Some(cached));
            }
            let full = root.join(&rel);
            match fs::read(&full) {
                Ok(bytes) => {
                    {
                        let mut idx = self.disk_index.write();
                        let prev = idx.insert(key.to_string(), bytes.len()).unwrap_or(0);
                        if prev != bytes.len() {
                            self.update_total_bytes(prev, bytes.len());
                        }
                    }
                    self.disk_cache
                        .write()
                        .insert(key.to_string(), bytes.clone());
                    return Ok(Some(bytes));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(FabricError::Internal(format!("R2 read failed: {e}"))),
            }
        }
        Ok(self.objects.read().get(key).cloned())
    }

    pub fn delete_key(&self, key: &str) -> Result<bool, FabricError> {
        let rel = Self::validate_key(key)?;
        if let Some(ref root) = self.root_dir {
            let full = root.join(&rel);
            let existed_on_disk = match fs::remove_file(&full) {
                Ok(()) => {
                    if let Some(parent) = full.parent() {
                        fsync_dir(parent);
                    }
                    true
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
                Err(e) => return Err(FabricError::Internal(format!("R2 delete failed: {e}"))),
            };
            self.disk_cache.write().remove(key);
            let removed = self.disk_index.write().remove(key);
            if let Some(prev_len) = removed {
                self.cache_bytes.fetch_sub(prev_len, Ordering::Relaxed);
                return Ok(true);
            }
            return Ok(existed_on_disk);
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
        let mut keys: Vec<String> = if self.root_dir.is_some() {
            self.disk_index
                .read()
                .keys()
                .filter(|k| k.starts_with(prefix))
                .cloned()
                .collect()
        } else {
            self.objects
                .read()
                .keys()
                .filter(|k| k.starts_with(prefix))
                .cloned()
                .collect()
        };
        keys.sort();
        keys
    }

    pub fn object_count(&self) -> usize {
        if self.root_dir.is_some() {
            self.disk_index.read().len()
        } else {
            self.objects.read().len()
        }
    }

    pub fn total_bytes(&self) -> usize {
        self.cache_bytes.load(Ordering::Relaxed)
    }

    pub fn cached_bytes(&self) -> usize {
        if self.root_dir.is_some() {
            self.disk_cache.read().bytes
        } else {
            self.cache_bytes.load(Ordering::Relaxed)
        }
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
