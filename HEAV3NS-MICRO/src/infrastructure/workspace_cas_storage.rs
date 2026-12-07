// [LAYER: INFRASTRUCTURE]
use crate::domain::types::tick_result::TurnReceipt;
use crate::infrastructure::workspace_cas_tx::{
    cas_fault_check, cas_telemetry, open_file_nofollow, sync_dir_strict,
};
use crate::infrastructure::workspace_fs_confined::ConfinedWorkspaceDir;
use crate::infrastructure::workspace_restore_tx::{
    has_pending_restore_tx_journal, recover_restore_tx_journal,
};
use crate::plumbing::hash_and_math::{lock_unpoison, now_ms};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// Matches `BroccoliGitAdmission.workspaceBytes` (`128 MiB`) as the workspace CAS byte ceiling.
pub const MAX_WORKSPACE_CAS_BYTES: u64 = 128 * 1024 * 1024;
/// Matches `load_recent_receipts` reader tail window (`4 MiB`).
pub const MAX_RECEIPTS_BYTES: u64 = 4 * 1024 * 1024;
/// Maximum retained snapshot manifests per workspace (index 0 baseline + up to 39 rolling).
pub const MAX_STORED_SNAPSHOTS: usize = 40;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CasFileEntry {
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CasSnapshotManifest {
    pub id: String,
    pub label: String,
    pub turn_number: u64,
    pub timestamp_ms: u64,
    pub files: BTreeMap<String, CasFileEntry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CasReconcileStats {
    pub tmp_blobs_removed: usize,
    pub tmp_manifests_removed: usize,
    pub tmp_receipts_removed: usize,
    pub tmp_restore_files_removed: usize,
    pub evicted_manifests: usize,
    pub orphan_blobs_removed: usize,
    pub committed_cas_bytes: u64,
}

#[cfg(unix)]
extern "C" {
    fn flock(fd: std::os::raw::c_int, operation: std::os::raw::c_int) -> std::os::raw::c_int;
}

#[cfg(unix)]
const LOCK_SH: std::os::raw::c_int = 1;
#[cfg(unix)]
const LOCK_EX: std::os::raw::c_int = 2;
#[cfg(unix)]
const LOCK_UN: std::os::raw::c_int = 8;

/// Writer-preferring in-process reader/writer lock paired with kernel `flock(LOCK_SH|LOCK_EX)`.
struct ReleasableProcessRwLock {
    state: Mutex<(usize, bool, usize)>, // (active_readers, writer_active, waiting_writers)
    cvar: std::sync::Condvar,
}

impl ReleasableProcessRwLock {
    fn new() -> Self {
        Self {
            state: Mutex::new((0, false, 0)),
            cvar: std::sync::Condvar::new(),
        }
    }

    fn lock_exclusive(&self) {
        let mut st = lock_unpoison(&self.state);
        st.2 += 1;
        while st.0 > 0 || st.1 {
            st = self.cvar.wait(st).unwrap_or_else(|e| e.into_inner());
        }
        st.2 -= 1;
        st.1 = true;
    }

    fn unlock_exclusive(&self) {
        let mut st = lock_unpoison(&self.state);
        st.1 = false;
        self.cvar.notify_all();
    }

    fn lock_shared(&self) {
        let mut st = lock_unpoison(&self.state);
        while st.1 || st.2 > 0 {
            st = self.cvar.wait(st).unwrap_or_else(|e| e.into_inner());
        }
        st.0 += 1;
    }

    fn unlock_shared(&self) {
        let mut st = lock_unpoison(&self.state);
        st.0 = st.0.saturating_sub(1);
        if st.0 == 0 {
            self.cvar.notify_all();
        }
    }
}

fn process_lock_for(canonical_root: &Path) -> Arc<ReleasableProcessRwLock> {
    static POOL: OnceLock<Mutex<HashMap<PathBuf, Weak<ReleasableProcessRwLock>>>> = OnceLock::new();
    let map = POOL.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = lock_unpoison(map);
    if guard.len() > 64 {
        guard.retain(|_, weak| weak.strong_count() > 0);
    }
    if let Some(existing) = guard.get(canonical_root).and_then(Weak::upgrade) {
        return existing;
    }
    let arc = Arc::new(ReleasableProcessRwLock::new());
    guard.insert(canonical_root.to_path_buf(), Arc::downgrade(&arc));
    arc
}

/// Exclusive cross-thread and cross-process lock guard (zero `Box::leak`, canonicalized key).
pub struct CasLock {
    file: fs::File,
    proc_lock: Arc<ReleasableProcessRwLock>,
}

impl Drop for CasLock {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            unsafe {
                let _ = flock(self.file.as_raw_fd(), LOCK_UN);
            }
        }
        self.proc_lock.unlock_exclusive();
    }
}

/// Shared cooperative reader transaction lock (`LOCK_SH`): allows concurrent cooperating readers
/// while strictly excluding in-flight restore/undo/capture mutations (`LOCK_EX`).
pub struct CasSharedLock {
    file: fs::File,
    proc_lock: Arc<ReleasableProcessRwLock>,
}

impl Drop for CasSharedLock {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            unsafe {
                let _ = flock(self.file.as_raw_fd(), LOCK_UN);
            }
        }
        self.proc_lock.unlock_shared();
    }
}

pub fn reject_if_symlink(path: &Path) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(format!(
                "Refusing symlink inside CAS root: '{}'",
                path.display()
            ));
        }
    }
    Ok(())
}

pub fn acquire_cas_lock(cas_root: &Path) -> Result<CasLock, String> {
    reject_if_symlink(cas_root)?;
    fs::create_dir_all(cas_root)
        .map_err(|e| format!("Failed creating CAS root '{}': {e}", cas_root.display()))?;
    reject_if_symlink(cas_root)?;
    let canonical = cas_root
        .canonicalize()
        .unwrap_or_else(|_| cas_root.to_path_buf());
    let proc_lock = process_lock_for(&canonical);
    proc_lock.lock_exclusive();
    let lock_path = canonical.join(".cas.lock");
    if let Err(e) = reject_if_symlink(&lock_path) {
        proc_lock.unlock_exclusive();
        return Err(e);
    }
    let mut opts = fs::OpenOptions::new();
    opts.create(true).read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let file = match opts.open(&lock_path) {
        Ok(f) => f,
        Err(e) => {
            proc_lock.unlock_exclusive();
            return Err(format!(
                "Failed opening CAS lock '{}': {e}",
                lock_path.display()
            ));
        }
    };
    #[cfg(unix)]
    {
        use std::os::unix::io::AsRawFd;
        loop {
            if unsafe { flock(file.as_raw_fd(), LOCK_EX) } == 0 {
                break;
            }
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            proc_lock.unlock_exclusive();
            return Err(format!(
                "Failed acquiring CAS flock '{}': {err}",
                lock_path.display()
            ));
        }
    }
    Ok(CasLock { file, proc_lock })
}

pub fn acquire_cas_shared_lock(cas_root: &Path) -> Result<CasSharedLock, String> {
    reject_if_symlink(cas_root)?;
    fs::create_dir_all(cas_root)
        .map_err(|e| format!("Failed creating CAS root '{}': {e}", cas_root.display()))?;
    reject_if_symlink(cas_root)?;
    let canonical = cas_root
        .canonicalize()
        .unwrap_or_else(|_| cas_root.to_path_buf());
    let proc_lock = process_lock_for(&canonical);
    proc_lock.lock_shared();
    let lock_path = canonical.join(".cas.lock");
    if let Err(e) = reject_if_symlink(&lock_path) {
        proc_lock.unlock_shared();
        return Err(e);
    }
    let mut opts = fs::OpenOptions::new();
    opts.create(true).read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let file = match opts.open(&lock_path) {
        Ok(f) => f,
        Err(e) => {
            proc_lock.unlock_shared();
            return Err(format!(
                "Failed opening CAS shared lock '{}': {e}",
                lock_path.display()
            ));
        }
    };
    #[cfg(unix)]
    {
        use std::os::unix::io::AsRawFd;
        loop {
            if unsafe { flock(file.as_raw_fd(), LOCK_SH) } == 0 {
                break;
            }
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            proc_lock.unlock_shared();
            return Err(format!(
                "Failed acquiring CAS shared flock '{}': {err}",
                lock_path.display()
            ));
        }
    }
    Ok(CasSharedLock { file, proc_lock })
}

fn is_regular_direct_child(dir: &Path, entry: &fs::DirEntry) -> bool {
    entry.path().parent() == Some(dir)
        && entry
            .file_type()
            .is_ok_and(|ft| ft.is_file() && !ft.is_symlink())
}

pub fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn validate_snapshot_manifest(m: &CasSnapshotManifest) -> Result<(), String> {
    if m.id.trim().is_empty()
        || m.id.contains('/')
        || m.id.contains('\\')
        || m.id.contains('\0')
        || m.id.contains("..")
    {
        return Err(format!(
            "CAS_MANIFEST_INVALID: unsafe snapshot id '{}'",
            m.id
        ));
    }
    for (rel, entry) in &m.files {
        ConfinedWorkspaceDir::parse_rel_components(rel)
            .map_err(|e| format!("CAS_MANIFEST_INVALID: unsafe rel_path '{rel}': {e}"))?;
        if !is_valid_sha256_hex(&entry.sha256) {
            return Err(format!(
                "CAS_MANIFEST_INVALID: unsafe sha256 '{}' for '{rel}'",
                entry.sha256
            ));
        }
    }
    Ok(())
}

pub fn load_manifests_with_paths(cas_root: &Path) -> Vec<(PathBuf, CasSnapshotManifest)> {
    let dir = cas_root.join("manifests");
    if reject_if_symlink(cas_root).is_err() || reject_if_symlink(&dir).is_err() {
        return Vec::new();
    }
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for entry in rd.flatten() {
        if !is_regular_direct_child(&dir, &entry) {
            continue;
        }
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str.starts_with(".tmp_") || !name_str.ends_with(".json") {
            continue;
        }
        let path = entry.path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(m) = serde_json::from_str::<CasSnapshotManifest>(&raw) {
                if validate_snapshot_manifest(&m).is_ok() {
                    list.push((path, m));
                }
            }
        }
    }
    list.sort_by(|(_, a), (_, b)| {
        (a.timestamp_ms, a.turn_number, a.id.as_str()).cmp(&(
            b.timestamp_ms,
            b.turn_number,
            b.id.as_str(),
        ))
    });
    list
}

pub fn committed_cas_bytes_locked(cas_root: &Path, _lock: &CasLock) -> u64 {
    let mut total = 0u64;
    let blobs_dir = cas_root.join("blobs");
    if reject_if_symlink(&blobs_dir).is_ok() {
        if let Ok(rd) = fs::read_dir(&blobs_dir) {
            for entry in rd.flatten() {
                if !is_regular_direct_child(&blobs_dir, &entry) {
                    continue;
                }
                if entry
                    .file_name()
                    .to_str()
                    .is_none_or(|s| s.contains(".tmp."))
                {
                    continue;
                }
                if let Ok(meta) = entry.metadata() {
                    total = total.saturating_add(meta.len());
                }
            }
        }
    }
    let manifests_dir = cas_root.join("manifests");
    if reject_if_symlink(&manifests_dir).is_ok() {
        if let Ok(rd) = fs::read_dir(&manifests_dir) {
            for entry in rd.flatten() {
                if !is_regular_direct_child(&manifests_dir, &entry) {
                    continue;
                }
                if entry
                    .file_name()
                    .to_str()
                    .is_none_or(|s| s.starts_with(".tmp_"))
                {
                    continue;
                }
                if let Ok(meta) = entry.metadata() {
                    total = total.saturating_add(meta.len());
                }
            }
        }
    }
    total
}

pub fn gc_unreferenced_blobs_locked(
    cas_root: &Path,
    manifests: &[(PathBuf, CasSnapshotManifest)],
    lock: &CasLock,
) -> usize {
    let empty: HashSet<&str> = HashSet::new();
    gc_unreferenced_blobs_with_pins_locked(cas_root, manifests, &empty, lock)
}

fn list_unreferenced_blob_paths_locked(
    cas_root: &Path,
    manifests: &[(PathBuf, CasSnapshotManifest)],
    pinned_hashes: &HashSet<&str>,
    _lock: &CasLock,
) -> Vec<PathBuf> {
    let mut live_hashes: HashSet<&str> = pinned_hashes.clone();
    for (_, snap) in manifests {
        for entry in snap.files.values() {
            live_hashes.insert(entry.sha256.as_str());
        }
    }
    let blobs_dir = cas_root.join("blobs");
    if reject_if_symlink(&blobs_dir).is_err() {
        return Vec::new();
    }
    let Ok(rd) = fs::read_dir(&blobs_dir) else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    for entry in rd.flatten() {
        if !is_regular_direct_child(&blobs_dir, &entry) {
            continue;
        }
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str.contains(".tmp.") {
            continue;
        }
        if !live_hashes.contains(name_str) {
            paths.push(entry.path());
        }
    }
    paths
}

pub fn gc_unreferenced_blobs_with_pins_locked(
    cas_root: &Path,
    manifests: &[(PathBuf, CasSnapshotManifest)],
    pinned_hashes: &HashSet<&str>,
    lock: &CasLock,
) -> usize {
    let mut removed = 0usize;
    for path in list_unreferenced_blob_paths_locked(cas_root, manifests, pinned_hashes, lock) {
        if fs::remove_file(path).is_ok() {
            removed += 1;
        }
    }
    removed
}

pub fn reconcile_cas_locked(
    cas_root: &Path,
    confined_opt: Option<&ConfinedWorkspaceDir>,
    max_snapshots: usize,
    lock: &CasLock,
) -> Result<(Vec<(PathBuf, CasSnapshotManifest)>, CasReconcileStats), String> {
    let empty: HashSet<&str> = HashSet::new();
    reconcile_cas_with_pins_locked(
        cas_root,
        confined_opt,
        max_snapshots,
        &empty,
        &empty,
        true,
        lock,
    )
}

pub fn reconcile_cas_with_pins_locked(
    cas_root: &Path,
    confined_opt: Option<&ConfinedWorkspaceDir>,
    max_snapshots: usize,
    pinned_hashes: &HashSet<&str>,
    pinned_manifests: &HashSet<&str>,
    reclaim_restore_journal: bool,
    lock: &CasLock,
) -> Result<(Vec<(PathBuf, CasSnapshotManifest)>, CasReconcileStats), String> {
    cas_fault_check("gc_or_reconcile")?;
    let mut stats = CasReconcileStats::default();
    if reclaim_restore_journal {
        match confined_opt {
            Some(confined) => {
                // Fail closed: NEVER run manifest eviction or blob GC while a crashed/corrupt restore journal exists!
                stats.tmp_restore_files_removed =
                    recover_restore_tx_journal(cas_root, Some(confined))?;
            }
            None => {
                // R2 fix: if workspace_root could not be opened via ConfinedWorkspaceDir (e.g. symlink/deleted),
                // NEVER fall back to trusting `journal.workspace_root`! Abort before GC if any journal exists.
                if !matches!(has_pending_restore_tx_journal(cas_root), Ok(false)) {
                    return Err("CAS_RECOVERY_CONFINEMENT_UNAVAILABLE: pending or unreadable restore journal with unavailable workspace root".to_string());
                }
            }
        }
    }
    let blobs_dir = cas_root.join("blobs");
    if reject_if_symlink(&blobs_dir).is_ok() {
        if let Ok(rd) = fs::read_dir(&blobs_dir) {
            for entry in rd.flatten() {
                if !is_regular_direct_child(&blobs_dir, &entry) {
                    continue;
                }
                if entry
                    .file_name()
                    .to_str()
                    .is_some_and(|s| s.contains(".tmp."))
                    && fs::remove_file(entry.path()).is_ok()
                {
                    stats.tmp_blobs_removed += 1;
                }
            }
        }
    }
    let manifests_dir = cas_root.join("manifests");
    if reject_if_symlink(&manifests_dir).is_ok() {
        if let Ok(rd) = fs::read_dir(&manifests_dir) {
            for entry in rd.flatten() {
                if !is_regular_direct_child(&manifests_dir, &entry) {
                    continue;
                }
                if entry
                    .file_name()
                    .to_str()
                    .is_some_and(|s| s.starts_with(".tmp_"))
                    && fs::remove_file(entry.path()).is_ok()
                {
                    stats.tmp_manifests_removed += 1;
                }
            }
        }
    }
    if reject_if_symlink(cas_root).is_ok() {
        if let Ok(rd) = fs::read_dir(cas_root) {
            for entry in rd.flatten() {
                if !is_regular_direct_child(cas_root, &entry) {
                    continue;
                }
                if entry
                    .file_name()
                    .to_str()
                    .is_some_and(|s| s.starts_with(".receipts.jsonl.tmp."))
                    && fs::remove_file(entry.path()).is_ok()
                {
                    stats.tmp_receipts_removed += 1;
                }
            }
        }
    }
    let mut manifests = load_manifests_with_paths(cas_root);
    let cap = max_snapshots.max(1);
    let mut evicted_any = false;
    while manifests.len() > cap {
        let Some(evict_idx) = manifests
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, (_, m))| !pinned_manifests.contains(m.id.as_str()))
            .map(|(i, _)| i)
        else {
            break;
        };
        match fs::remove_file(&manifests[evict_idx].0) {
            Ok(()) => {
                manifests.remove(evict_idx);
                stats.evicted_manifests += 1;
                evicted_any = true;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                manifests.remove(evict_idx);
                evicted_any = true;
            }
            Err(_) => break, // NEVER remove from manifests Vec or GC blobs if manifest unlink failed!
        }
    }
    let mut manifests_synced = false;
    if evicted_any || stats.tmp_manifests_removed > 0 {
        // Strict C2.1 durability barrier: manifests/ sync failure MUST abort BEFORE blob GC!
        cas_fault_check("reconcile_manifests_dir_sync")
            .and_then(|()| sync_dir_strict(&manifests_dir))?;
        manifests_synced = true;
    }
    if stats.tmp_receipts_removed > 0 {
        cas_fault_check("reconcile_cas_root_dir_sync").and_then(|()| sync_dir_strict(cas_root))?;
    }
    let orphan_blobs =
        list_unreferenced_blob_paths_locked(cas_root, &manifests, pinned_hashes, lock);
    if !orphan_blobs.is_empty() {
        if !manifests_synced {
            // Unconditional C2.1 retry barrier: if a prior manifest unlink (in reconcile, eviction,
            // open(), or before SIGKILL) was never dir-synced, sync manifests/ strictly BEFORE unlinking blobs!
            cas_fault_check("reconcile_manifests_dir_sync")
                .and_then(|()| sync_dir_strict(&manifests_dir))?;
        }
        for path in orphan_blobs {
            if fs::remove_file(path).is_ok() {
                stats.orphan_blobs_removed += 1;
            }
        }
    }
    if stats.orphan_blobs_removed > 0 || stats.tmp_blobs_removed > 0 {
        cas_fault_check("reconcile_blobs_dir_sync").and_then(|()| sync_dir_strict(&blobs_dir))?;
    }
    stats.committed_cas_bytes = committed_cas_bytes_locked(cas_root, lock);
    Ok((manifests, stats))
}

fn baseline_and_pinned_retained_bytes(
    cas_root: &Path,
    manifests: &[(PathBuf, CasSnapshotManifest)],
    pinned_hashes: &HashSet<&str>,
    pinned_manifests: &HashSet<&str>,
) -> u64 {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut total = 0u64;
    for (idx, (m_path, manifest)) in manifests.iter().enumerate() {
        if idx == 0 || pinned_manifests.contains(manifest.id.as_str()) {
            total = total.saturating_add(fs::metadata(m_path).map(|m| m.len()).unwrap_or(0));
            for entry in manifest.files.values() {
                if is_valid_sha256_hex(&entry.sha256) && seen.insert(entry.sha256.as_str()) {
                    let p = cas_root.join("blobs").join(&entry.sha256);
                    if let Ok(meta) = fs::metadata(&p) {
                        total = total.saturating_add(meta.len());
                    }
                }
            }
        }
    }
    for &h in pinned_hashes {
        if is_valid_sha256_hex(h) && seen.insert(h) {
            let p = cas_root.join("blobs").join(h);
            if let Ok(meta) = fs::metadata(&p) {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

/// Pre-write admission check over combined `blobs/` + `manifests/` logical bytes.
/// Preserves the index-0 baseline, any pinned manifest IDs (e.g. active restore/undo targets),
/// and any pinned on-disk blobs (`pinned_hashes`), rejecting infeasible writes BEFORE eviction.
pub fn ensure_cas_budget_locked(
    cas_root: &Path,
    needed_new_bytes: u64,
    max_cas_bytes: u64,
    manifests: &mut Vec<(PathBuf, CasSnapshotManifest)>,
    pinned_hashes: &HashSet<&str>,
    pinned_manifests: &HashSet<&str>,
    lock: &CasLock,
) -> Result<u64, String> {
    if needed_new_bytes > max_cas_bytes {
        return Err(format!(
            "CAS_BUDGET_EXCEEDED: incoming snapshot requires {needed_new_bytes} bytes, exceeding workspace CAS budget of {max_cas_bytes} bytes"
        ));
    }
    let min_retained =
        baseline_and_pinned_retained_bytes(cas_root, manifests, pinned_hashes, pinned_manifests);
    if min_retained.saturating_add(needed_new_bytes) > max_cas_bytes {
        return Err(format!(
            "CAS_BUDGET_EXCEEDED: retained ({min_retained} bytes) + incoming ({needed_new_bytes} bytes) exceeds workspace CAS budget ({max_cas_bytes} bytes); existing snapshots preserved"
        ));
    }
    let manifests_dir = cas_root.join("manifests");
    let blobs_dir = cas_root.join("blobs");
    let mut current = committed_cas_bytes_locked(cas_root, lock);
    while current.saturating_add(needed_new_bytes) > max_cas_bytes {
        let Some(evict_idx) = manifests
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, (_, m))| !pinned_manifests.contains(m.id.as_str()))
            .map(|(i, _)| i)
        else {
            break;
        };
        let evicted_path = manifests[evict_idx].0.clone(); // preserve index 0 baseline & pinned manifests
        if let Err(e) = fs::remove_file(&evicted_path) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(format!(
                    "CAS_EVICTION_UNLINK_FAILED: '{}': {e}",
                    evicted_path.display()
                ));
            }
        }
        manifests.remove(evict_idx);
        // Durability ordering: flush manifest unlink to `manifests/` BEFORE unlinking newly unreferenced blobs!
        sync_dir_strict(&manifests_dir)?;
        let removed_blobs =
            gc_unreferenced_blobs_with_pins_locked(cas_root, manifests, pinned_hashes, lock);
        if removed_blobs > 0 {
            sync_dir_strict(&blobs_dir)?;
        }
        current = committed_cas_bytes_locked(cas_root, lock);
    }
    if current.saturating_add(needed_new_bytes) > max_cas_bytes {
        return Err(format!(
            "CAS_BUDGET_EXCEEDED: committed ({current} bytes) + incoming ({needed_new_bytes} bytes) exceeds workspace CAS budget ({max_cas_bytes} bytes); existing snapshots preserved"
        ));
    }
    Ok(current)
}

pub fn load_recent_receipts_bounded(cas_root: &Path, limit: usize) -> Vec<TurnReceipt> {
    use std::io::{Read, Seek, SeekFrom};
    let path = cas_root.join("receipts.jsonl");
    if reject_if_symlink(&path).is_err() {
        return Vec::new();
    }
    let Ok(mut file) = open_file_nofollow(&path) else {
        return Vec::new();
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let truncated = len > MAX_RECEIPTS_BYTES;
    if truncated
        && file
            .seek(SeekFrom::Start(len - MAX_RECEIPTS_BYTES))
            .is_err()
    {
        return Vec::new();
    }
    let mut buf = Vec::new();
    if file.take(MAX_RECEIPTS_BYTES).read_to_end(&mut buf).is_err() {
        return Vec::new();
    }
    let raw = String::from_utf8_lossy(&buf);
    let lines = raw.lines().skip(usize::from(truncated));
    let mut parsed: Vec<TurnReceipt> = lines
        .filter_map(|l| serde_json::from_str::<TurnReceipt>(l).ok())
        .collect();
    if parsed.len() > limit {
        parsed = parsed.split_off(parsed.len() - limit);
    }
    parsed
}

pub fn append_turn_receipt_locked(
    cas_root: &Path,
    receipt: &TurnReceipt,
    max_receipts_bytes: u64,
    _lock: &CasLock,
) -> Result<(), String> {
    let path = cas_root.join("receipts.jsonl");
    reject_if_symlink(&path)?;
    let line = serde_json::to_string(receipt)
        .map_err(|e| format!("Failed serializing turn receipt: {e}"))?;
    let entry_bytes = (line.len() as u64).saturating_add(1);
    if entry_bytes > max_receipts_bytes {
        return Err(format!(
            "RECEIPT_TOO_LARGE: single receipt ({entry_bytes} bytes) exceeds max receipts budget ({max_receipts_bytes} bytes); existing receipts preserved"
        ));
    }
    let existed_before = fs::symlink_metadata(&path).is_ok();
    let current_len = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    // Check if an interrupted prior append left a torn line lacking a trailing newline!
    let needs_leading_nl = if current_len > 0 {
        use std::io::{Read, Seek, SeekFrom};
        open_file_nofollow(&path).ok().is_some_and(|mut rf| {
            let mut last = [0u8; 1];
            rf.seek(SeekFrom::End(-1)).is_ok()
                && rf.read_exact(&mut last).is_ok()
                && last[0] != b'\n'
        })
    } else {
        false
    };
    let effective_bytes = entry_bytes.saturating_add(u64::from(needs_leading_nl));
    if current_len.saturating_add(effective_bytes) <= max_receipts_bytes {
        let mut opts = fs::OpenOptions::new();
        opts.create(true).append(true);
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600).custom_flags(0x0100);
        }
        #[cfg(all(
            target_os = "linux",
            any(target_arch = "x86_64", target_arch = "x86", target_arch = "riscv64")
        ))]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600).custom_flags(0x20000);
        }
        #[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600).custom_flags(0x8000);
        }
        #[cfg(all(
            unix,
            not(target_os = "macos"),
            not(all(
                target_os = "linux",
                any(
                    target_arch = "x86_64",
                    target_arch = "x86",
                    target_arch = "riscv64",
                    target_arch = "aarch64",
                    target_arch = "arm"
                )
            ))
        ))]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts
            .open(&path)
            .map_err(|e| format!("Failed opening receipts.jsonl: {e}"))?;
        if needs_leading_nl {
            file.write_all(b"\n")
                .map_err(|e| format!("Failed healing receipts.jsonl newline: {e}"))?;
        }
        writeln!(file, "{line}").map_err(|e| format!("Failed writing receipts.jsonl: {e}"))?;
        file.sync_all()
            .map_err(|e| format!("Failed syncing receipts.jsonl: {e}"))?;
        cas_telemetry::record_file_sync();
        if !existed_before {
            sync_dir_strict(cas_root)?;
        }
        return Ok(());
    }
    compact_receipts_atomic(cas_root, &path, &line, max_receipts_bytes)
}

fn compact_receipts_atomic(
    cas_root: &Path,
    path: &Path,
    new_line: &str,
    max_receipts_bytes: u64,
) -> Result<(), String> {
    use std::io::Read;
    let raw_bytes = match open_file_nofollow(path) {
        Ok(mut f) => {
            let mut buf = Vec::new();
            f.read_to_end(&mut buf)
                .map_err(|e| format!("Failed reading receipts.jsonl for compaction: {e}"))?;
            buf
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(format!("Failed opening receipts.jsonl for compaction: {e}")),
    };
    let existing = String::from_utf8_lossy(&raw_bytes);
    let mut lines: Vec<String> = existing
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(ToString::to_string)
        .collect();
    lines.push(new_line.to_string());
    let cap = max_receipts_bytes as usize;
    let mut kept_rev: Vec<&str> = Vec::new();
    let mut used = 0usize;
    for l in lines.iter().rev() {
        let need = l.len().saturating_add(1);
        if used.saturating_add(need) <= cap {
            kept_rev.push(l.as_str());
            used = used.saturating_add(need);
        } else {
            break;
        }
    }
    kept_rev.reverse();
    let mut out = String::with_capacity(used);
    for l in kept_rev {
        out.push_str(l);
        out.push('\n');
    }
    static RECEIPT_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = RECEIPT_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = cas_root.join(format!(
        ".receipts.jsonl.tmp.{}.{}.{}",
        std::process::id(),
        now_ms(),
        seq
    ));
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let write_res = (|| -> Result<(), String> {
        let mut f = opts.open(&tmp).map_err(|e| format!("{e}"))?;
        f.write_all(out.as_bytes()).map_err(|e| format!("{e}"))?;
        cas_fault_check("receipt_compact_sync")?;
        f.sync_all().map_err(|e| format!("{e}"))?;
        cas_telemetry::record_file_sync();
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Failed writing compacted receipts temp file: {e}"));
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Failed committing compacted receipts.jsonl: {e}")
    })?;
    cas_fault_check("receipt_compact_dir_sync").and_then(|()| sync_dir_strict(cas_root))?;
    Ok(())
}
