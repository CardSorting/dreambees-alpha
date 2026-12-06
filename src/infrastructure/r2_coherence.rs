// [LAYER: INFRASTRUCTURE]
//! Cross-process OS-level advisory lockfile (`DiskFileLock`) via `flock(2)` on Unix,
//! crash-safe atomic file writers with parent-directory `fsync` and temp-file cleanup,
//! and filesystem free-space preflight helpers.

use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use uuid::Uuid;

use crate::domain::FabricError;

/// RAII cleanup guard for temporary files created during atomic writes.
/// If not explicitly disarmed via `commit()`, removes the temp file on drop
/// so interrupted or failed writes never leak multi-GB orphan `.tmp.*` files.
pub struct TempFileGuard {
    path: PathBuf,
    armed: bool,
}

impl TempFileGuard {
    pub fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Best-effort `fsync` on a parent directory so atomic renames and unlinks survive
/// sudden power loss or kernel panic on APFS / ext4 / XFS.
pub fn fsync_dir(dir: &Path) {
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
}

/// Returns available free bytes for unprivileged users on the filesystem containing `path`.
#[cfg(unix)]
pub fn disk_free_bytes(path: &Path) -> Option<u64> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let probe = if path.exists() {
        path
    } else {
        path.parent().unwrap_or(Path::new("."))
    };
    let c_path = CString::new(probe.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) };
    if rc != 0 {
        return None;
    }
    #[allow(clippy::unnecessary_cast)]
    let frsize: u64 = if stat.f_frsize > 0 {
        stat.f_frsize as u64
    } else {
        stat.f_bsize as u64
    };
    #[allow(clippy::unnecessary_cast)]
    let avail_blocks: u64 = stat.f_bavail as u64;
    Some(avail_blocks.saturating_mul(frsize))
}

#[cfg(not(unix))]
pub fn disk_free_bytes(_path: &Path) -> Option<u64> {
    None
}

/// RAII cross-process lockfile guard.
///
/// On Unix/macOS, holds an open file descriptor locked with `flock(LOCK_EX | LOCK_NB)`.
/// The kernel automatically releases the lock on process exit, crash, `SIGKILL`, or OOM —
/// eliminating stale-lock deletion races that previously allowed concurrent processes to
/// corrupt `D1Ledger` files when operations exceeded 30 seconds.
pub struct DiskFileLock {
    #[allow(dead_code)]
    path: PathBuf,
    #[cfg(unix)]
    file: File,
    #[cfg(not(unix))]
    token: String,
}

impl Drop for DiskFileLock {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            // Release flock without unlinking the file so concurrent waiters always
            // synchronize on the exact same inode (classic POSIX flock safety invariant).
            unsafe {
                libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
            }
        }
        #[cfg(not(unix))]
        {
            if let Ok(contents) = fs::read_to_string(&self.path) {
                if contents.trim() == self.token {
                    let _ = fs::remove_file(&self.path);
                }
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
    file.sync_all()?;
    if let Some(parent) = path.parent() {
        fsync_dir(parent);
    }
    Ok(())
}

/// Streams output directly into a sibling temporary file through a 256 KiB `BufWriter`,
/// flushes and `fsync`s the file, atomically renames it over `path`, and `fsync`s the
/// parent directory. Automatically cleans up the temp file on any error.
pub fn atomic_write_stream<F>(path: &Path, write_fn: F) -> Result<(), FabricError>
where
    F: FnOnce(&mut BufWriter<File>) -> Result<(), FabricError>,
{
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| FabricError::Internal(format!("failed to create parent dir: {e}")))?;
    }
    let tmp_name = format!(
        ".{}.tmp.{}.{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("artifact"),
        std::process::id(),
        Uuid::new_v4()
    );
    let tmp_path = path.with_file_name(tmp_name);
    let mut guard = TempFileGuard::new(tmp_path.clone());

    {
        let f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
            .map_err(|e| FabricError::Internal(format!("failed to create temp file: {e}")))?;
        let mut writer = BufWriter::with_capacity(256 * 1024, f);
        write_fn(&mut writer)?;
        writer
            .flush()
            .map_err(|e| FabricError::Internal(format!("failed to flush temp file: {e}")))?;
        let inner = writer
            .into_inner()
            .map_err(|e| FabricError::Internal(format!("failed to finalize temp writer: {e}")))?;
        inner
            .sync_all()
            .map_err(|e| FabricError::Internal(format!("failed to fsync temp file: {e}")))?;
    }

    fs::rename(&tmp_path, path)
        .map_err(|e| FabricError::Internal(format!("failed to rename temp file: {e}")))?;
    guard.disarm();

    if let Some(parent) = path.parent() {
        fsync_dir(parent);
    }
    Ok(())
}

/// Atomically writes `bytes` to `path` with temp-file cleanup on failure and parent-dir `fsync`.
pub fn atomic_write_file(path: &Path, bytes: &[u8]) -> Result<(), FabricError> {
    atomic_write_stream(path, |writer| {
        writer
            .write_all(bytes)
            .map_err(|e| FabricError::Internal(format!("failed to write temp file: {e}")))
    })
}

/// Atomically rotates `src` to `dst` using a hard link + atomic rename when on the same
/// filesystem (zero extra copy I/O and O(1) latency on APFS/ext4), falling back to a
/// crash-safe streamed atomic copy across filesystems.
pub fn atomic_backup_existing(src: &Path, dst: &Path) -> Result<(), FabricError> {
    if !src.exists() {
        return Ok(());
    }
    let link_tmp_name = format!(
        ".{}.baklink.{}.{}",
        dst.file_name().and_then(|n| n.to_str()).unwrap_or("backup"),
        std::process::id(),
        Uuid::new_v4()
    );
    let link_tmp = dst.with_file_name(link_tmp_name);
    let mut guard = TempFileGuard::new(link_tmp.clone());

    if fs::hard_link(src, &link_tmp).is_ok() {
        fs::rename(&link_tmp, dst)
            .map_err(|e| FabricError::Internal(format!("failed to rotate backup link: {e}")))?;
        // On POSIX, rename(A, B) is a no-op if A and B already share the same inode;
        // ensure any leftover link_tmp is removed before disarming the guard.
        if link_tmp.exists() {
            let _ = fs::remove_file(&link_tmp);
        }
        guard.disarm();
        if let Some(parent) = dst.parent() {
            fsync_dir(parent);
        }
        return Ok(());
    }

    // Fallback: stream-copy src to dst atomically without loading into RAM
    atomic_write_stream(dst, |writer| {
        let mut reader = File::open(src)
            .map_err(|e| FabricError::Internal(format!("failed to open backup source: {e}")))?;
        std::io::copy(&mut reader, writer)
            .map_err(|e| FabricError::Internal(format!("failed to stream backup copy: {e}")))?;
        Ok(())
    })
}

/// Cleans up orphaned `.tmp.*` and `.baklink.*` files older than `min_age` in `dir`.
pub fn cleanup_stale_temp_files(dir: &Path, min_age: Duration) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let now = SystemTime::now();
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with('.') || (!name.contains(".tmp.") && !name.contains(".baklink.")) {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            if !meta.is_file() {
                continue;
            }
            if let Ok(modified) = meta.modified() {
                if now.duration_since(modified).unwrap_or(Duration::ZERO) >= min_age
                    && fs::remove_file(&path).is_ok()
                {
                    removed += 1;
                }
            }
        }
    }
    if removed > 0 {
        fsync_dir(dir);
    }
    removed
}

#[cfg(unix)]
pub fn acquire_lock_at(path: &Path, timeout_ms: u64) -> Result<DiskFileLock, FabricError> {
    use std::os::unix::io::AsRawFd;

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| FabricError::Internal(format!("failed to create lock dir: {e}")))?;
    }

    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|e| {
            FabricError::Internal(format!("failed to open lock {}: {e}", path.display()))
        })?;

    let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms.max(100));
    let mut sleep_ms = 5u64;

    loop {
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc == 0 {
            let meta = format!(
                "{{\"pid\":{},\"token\":\"{}\",\"acquired_at_ms\":{}}}\n",
                std::process::id(),
                Uuid::new_v4(),
                now_epoch_ms()
            );
            let _ = file.set_len(0);
            let _ = file.seek(SeekFrom::Start(0));
            let _ = file.write_all(meta.as_bytes());
            let _ = file.sync_data();
            return Ok(DiskFileLock {
                path: path.to_path_buf(),
                file,
            });
        }
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::EWOULDBLOCK) || err.raw_os_error() == Some(libc::EAGAIN)
        {
            if std::time::Instant::now() >= deadline {
                let mut holder = String::new();
                let _ = file.seek(SeekFrom::Start(0));
                let _ = file.read_to_string(&mut holder);
                let holder_info = holder.trim();
                let suffix = if holder_info.is_empty() {
                    String::new()
                } else {
                    format!(" (holder: {holder_info})")
                };
                return Err(FabricError::Conflict(format!(
                    "timed out acquiring lock at {}{suffix}",
                    path.display()
                )));
            }
            std::thread::sleep(Duration::from_millis(sleep_ms));
            sleep_ms = (sleep_ms * 2).min(50);
        } else if err.raw_os_error() == Some(libc::EINTR) {
            continue;
        } else {
            return Err(FabricError::Internal(format!(
                "failed to flock {}: {err}",
                path.display()
            )));
        }
    }
}

#[cfg(not(unix))]
pub fn acquire_lock_at(path: &Path, timeout_ms: u64) -> Result<DiskFileLock, FabricError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| FabricError::Internal(format!("failed to create lock dir: {e}")))?;
    }
    let token = Uuid::new_v4().to_string();
    let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms.max(100));

    loop {
        match write_new_file_exclusive(path, token.as_bytes()) {
            Ok(()) => {
                return Ok(DiskFileLock {
                    path: path.to_path_buf(),
                    token,
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if std::time::Instant::now() >= deadline {
                    return Err(FabricError::Conflict(format!(
                        "timed out acquiring lock at {}",
                        path.display()
                    )));
                }
                std::thread::sleep(Duration::from_millis(10));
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
