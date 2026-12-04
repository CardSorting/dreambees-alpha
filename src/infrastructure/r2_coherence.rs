// [LAYER: INFRASTRUCTURE]
//! Cross-process advisory lockfile (`DiskFileLock`) with bounded wait and stale-lock recovery,
//! plus atomic file write helpers.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use uuid::Uuid;

use crate::domain::FabricError;

/// RAII cross-process lockfile guard. Deletes the lockfile only if its ownership token matches.
pub struct DiskFileLock {
    path: PathBuf,
    token: String,
}

impl Drop for DiskFileLock {
    fn drop(&mut self) {
        if let Ok(contents) = fs::read_to_string(&self.path) {
            if contents.trim() == self.token {
                let _ = fs::remove_file(&self.path);
            }
        }
    }
}

pub fn write_new_file_exclusive(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

pub fn atomic_write_file(path: &Path, bytes: &[u8]) -> Result<(), FabricError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| FabricError::Internal(format!("failed to create parent dir: {e}")))?;
    }
    let tmp_name = format!(
        ".{}.tmp.{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("artifact"),
        Uuid::new_v4()
    );
    let tmp_path = path.with_file_name(tmp_name);
    {
        let mut f = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp_path)
            .map_err(|e| FabricError::Internal(format!("failed to open temp file: {e}")))?;
        f.write_all(bytes)
            .and_then(|_| f.sync_all())
            .map_err(|e| FabricError::Internal(format!("failed to write temp file: {e}")))?;
    }
    fs::rename(&tmp_path, path)
        .map_err(|e| FabricError::Internal(format!("failed to rename temp file: {e}")))?;
    Ok(())
}

pub fn acquire_lock_at(path: &Path, timeout_ms: u64) -> Result<DiskFileLock, FabricError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| FabricError::Internal(format!("failed to create lock dir: {e}")))?;
    }
    let token = Uuid::new_v4().to_string();
    let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms.max(100));
    let stale_after = Duration::from_secs(30);

    loop {
        match write_new_file_exclusive(path, token.as_bytes()) {
            Ok(()) => {
                return Ok(DiskFileLock {
                    path: path.to_path_buf(),
                    token,
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if let Ok(meta) = fs::metadata(path) {
                    if let Ok(modified) = meta.modified() {
                        if SystemTime::now()
                            .duration_since(modified)
                            .unwrap_or(Duration::ZERO)
                            > stale_after
                        {
                            let _ = fs::remove_file(path);
                            continue;
                        }
                    }
                }
                if std::time::Instant::now() >= deadline {
                    return Err(FabricError::Conflict(format!(
                        "timed out acquiring lock at {}",
                        path.display()
                    )));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => {
                return Err(FabricError::Internal(format!(
                    "failed to acquire lock {}: {e}",
                    path.display()
                )));
            }
        }
    }
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_millis() as u64
}
