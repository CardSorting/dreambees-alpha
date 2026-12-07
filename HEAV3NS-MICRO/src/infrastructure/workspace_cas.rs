// [LAYER: INFRASTRUCTURE]
use crate::domain::interfaces::IWorkspaceSnapshotCas;
use crate::domain::types::tick_result::{FileChangeReceipt, TurnReceipt};
use crate::infrastructure::search_tools::is_ignored_dir;
use crate::infrastructure::workspace_cas_codec::{
    decode_blob_to_vec_bounded, ingest_opened_file_streaming_budgeted, max_staging_bytes_for,
    probe_encoded_size_opened_file, stream_hash_opened_file, validate_existing_blob_header,
};
use crate::infrastructure::workspace_cas_storage::{
    acquire_cas_lock, acquire_cas_shared_lock, append_turn_receipt_locked,
    committed_cas_bytes_locked, ensure_cas_budget_locked, gc_unreferenced_blobs_with_pins_locked,
    is_valid_sha256_hex, load_manifests_with_paths, load_recent_receipts_bounded,
    reconcile_cas_locked, reconcile_cas_with_pins_locked, reject_if_symlink, CasLock,
    CasSharedLock,
};
pub use crate::infrastructure::workspace_cas_storage::{
    CasFileEntry, CasReconcileStats, CasSnapshotManifest, MAX_RECEIPTS_BYTES, MAX_STORED_SNAPSHOTS,
    MAX_WORKSPACE_CAS_BYTES,
};
use crate::infrastructure::workspace_cas_tx::{
    cas_fault_check, cas_telemetry, sync_dir_strict, CasBudgetLedger,
};
use crate::infrastructure::workspace_fs_confined::{ConfinedLeafState, ConfinedWorkspaceDir};
use crate::infrastructure::workspace_restore_tx::{
    execute_confined_restore_tx, has_pending_restore_tx_journal, recover_restore_tx_journal,
};
use crate::plumbing::hash_and_math::{fnv1a_32, now_ms};
use crate::plumbing::secret_redactor::{CredentialDenyScope, DeterministicSecretRedactor};
use crate::plumbing::text_tokens::{count_diff_line_stats, render_unified_diff};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_CAS_TRACKED_FILES: usize = 25_000;
pub const MAX_SINGLE_BLOB_BYTES: u64 = 2 * 1024 * 1024;
const MAX_DIFF_TEXT_BYTES: u64 = 2 * 1024 * 1024;

/// Pure-Rust Streaming Transactional Content-Addressable Workspace Snapshot Store (`CAS`).
/// - Ingestion: bounded-memory streaming with pre-write `CasBudgetLedger` reservations, descriptor-relative
///   workspace walking (`ConfinedWorkspaceDir`), and per-file `FileIdentity` mutation detection.
///   Note: snapshot capture provides cooperative isolation under `CasLock` and per-file consistency against
///   uncooperative writers; it does NOT provide cross-file point-in-time snapshot isolation against uncooperative writers.
/// - Restoration & Undo: single-pass verified staging + WAL-ordered 5-state FSM (`RestoreTxJournal`) + POSIX `*at` confinement.
/// - Visibility: per-file atomicity (`linkat` backups + `renameat`) and cooperative reader isolation (`CasSharedLock` / `read_transaction`);
///   uncooperative external POSIX readers on an in-place directory can observe mixed generations during multi-file publication.
/// - Identity: canonical `SHA-256(original uncompressed bytes)`, versioned `HCASOBJ` v1 + legacy raw compatible.
pub struct WorkspaceSnapshotCas {
    workspace_root: PathBuf,
    cas_root: PathBuf,
    snapshots: Vec<CasSnapshotManifest>,
    max_cas_bytes: u64,
    max_receipts_bytes: u64,
    max_single_blob_bytes: u64,
}

impl WorkspaceSnapshotCas {
    pub fn open(workspace_root: &Path) -> Self {
        let canonical_ws = workspace_root
            .canonicalize()
            .unwrap_or_else(|_| workspace_root.to_path_buf());
        let ws_hash = format!(
            "{:08x}",
            fnv1a_32(canonical_ws.to_string_lossy().as_bytes())
        );
        let base_state = std::env::var("HOME")
            .ok()
            .filter(|h| !h.is_empty())
            .map(|h| PathBuf::from(h).join(".heav3ns"))
            .unwrap_or_else(|| std::env::temp_dir().join("heav3ns-state"));
        let cas_root = base_state.join("workspaces").join(ws_hash);
        let blobs_dir = cas_root.join("blobs");
        let manifests_dir = cas_root.join("manifests");
        if reject_if_symlink(&cas_root).is_ok()
            && reject_if_symlink(&blobs_dir).is_ok()
            && reject_if_symlink(&manifests_dir).is_ok()
        {
            let _ = fs::create_dir_all(&blobs_dir);
            let _ = fs::create_dir_all(&manifests_dir);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if reject_if_symlink(&cas_root).is_ok() {
                    let _ = fs::set_permissions(&cas_root, fs::Permissions::from_mode(0o700));
                }
            }
        }
        let snapshots = match acquire_cas_lock(&cas_root) {
            Ok(lock) => {
                // D4 fix: pin `workspace_root` via ConfinedWorkspaceDir so startup recovery can NEVER
                // be redirected to an unrelated directory named inside a crafted journal!
                let confined = ConfinedWorkspaceDir::open(workspace_root).ok();
                match reconcile_cas_locked(
                    &cas_root,
                    confined.as_ref(),
                    MAX_STORED_SNAPSHOTS,
                    &lock,
                ) {
                    Ok((manifests, _)) => manifests.into_iter().map(|(_, m)| m).collect(),
                    Err(_) => Self::load_existing_manifests(&cas_root),
                }
            }
            Err(_) => Self::load_existing_manifests(&cas_root),
        };
        Self {
            workspace_root: workspace_root.to_path_buf(),
            cas_root,
            snapshots,
            max_cas_bytes: MAX_WORKSPACE_CAS_BYTES,
            max_receipts_bytes: MAX_RECEIPTS_BYTES,
            max_single_blob_bytes: MAX_SINGLE_BLOB_BYTES,
        }
    }

    pub fn with_max_cas_bytes(mut self, max_bytes: u64) -> Self {
        self.max_cas_bytes = max_bytes;
        self
    }
    pub fn with_max_receipts_bytes(mut self, max_bytes: u64) -> Self {
        self.max_receipts_bytes = max_bytes;
        self
    }
    pub fn with_max_single_blob_bytes(mut self, max_bytes: u64) -> Self {
        self.max_single_blob_bytes = max_bytes;
        self
    }
    pub fn cas_root(&self) -> &Path {
        &self.cas_root
    }
    pub fn snapshots(&self) -> &[CasSnapshotManifest] {
        &self.snapshots
    }
    pub fn earliest_snapshot_id(&self) -> Option<&str> {
        self.snapshots.first().map(|s| s.id.as_str())
    }
    pub fn latest_snapshot_id(&self) -> Option<&str> {
        self.snapshots.last().map(|s| s.id.as_str())
    }

    pub fn reconcile(&mut self) -> Result<CasReconcileStats, String> {
        let lock = acquire_cas_lock(&self.cas_root)?;
        let confined = ConfinedWorkspaceDir::open(&self.workspace_root)?;
        let recovered = recover_restore_tx_journal(&self.cas_root, Some(&confined))?;
        let (manifests, mut stats) = reconcile_cas_with_pins_locked(
            &self.cas_root,
            Some(&confined),
            MAX_STORED_SNAPSHOTS,
            &HashSet::new(),
            &HashSet::new(),
            false,
            &lock,
        )?;
        stats.tmp_restore_files_removed = stats.tmp_restore_files_removed.saturating_add(recovered);
        self.snapshots = manifests.into_iter().map(|(_, m)| m).collect();
        Ok(stats)
    }

    /// Acquires a shared cooperative lock (`LOCK_SH`) after ensuring no unrecovered crash journal exists.
    /// If a crashed restore journal is found, upgrades cleanly to `LOCK_EX` to complete recovery (or fails closed
    /// on corruption) before re-acquiring `LOCK_SH`. Cooperating readers therefore NEVER observe a torn state.
    fn acquire_clean_shared_lock(&self) -> Result<(CasSharedLock, ConfinedWorkspaceDir), String> {
        loop {
            let shared = acquire_cas_shared_lock(&self.cas_root)?;
            if !has_pending_restore_tx_journal(&self.cas_root)? {
                let confined = ConfinedWorkspaceDir::open(&self.workspace_root)?;
                return Ok((shared, confined));
            }
            drop(shared);
            let _excl = acquire_cas_lock(&self.cas_root)?;
            let confined = ConfinedWorkspaceDir::open(&self.workspace_root)?;
            recover_restore_tx_journal(&self.cas_root, Some(&confined))?;
        }
    }

    /// Executes a cooperating read transaction under shared `CasSharedLock` (`flock(LOCK_SH)`)
    /// and a descriptor-pinned `ConfinedWorkspaceDir`. Cooperating readers never observe
    /// mixed generations during in-flight or crashed restore/undo transactions.
    pub fn read_transaction<T, F>(&self, f: F) -> Result<T, String>
    where
        F: FnOnce(&ConfinedWorkspaceDir) -> Result<T, String>,
    {
        let (_shared, confined) = self.acquire_clean_shared_lock()?;
        f(&confined)
    }

    /// Executes a cooperating write operation (e.g. VFS `/commit`, journal fallback) serialized
    /// under exclusive `CasLock` after ensuring any pending `RestoreTxJournal` is recovered first.
    pub fn execute_under_exclusive_lock<T, F>(&self, f: F) -> Result<T, String>
    where
        F: FnOnce(&ConfinedWorkspaceDir) -> Result<T, String>,
    {
        let _lock = acquire_cas_lock(&self.cas_root)?;
        let confined = ConfinedWorkspaceDir::open(&self.workspace_root)?;
        recover_restore_tx_journal(&self.cas_root, Some(&confined))?;
        f(&confined)
    }

    pub fn append_turn_receipt(&self, receipt: &TurnReceipt) {
        if let Ok(lock) = acquire_cas_lock(&self.cas_root) {
            let _ =
                append_turn_receipt_locked(&self.cas_root, receipt, self.max_receipts_bytes, &lock);
        }
    }

    pub fn load_recent_receipts(&self, limit: usize) -> Vec<TurnReceipt> {
        let Ok(_shared) = acquire_cas_shared_lock(&self.cas_root) else {
            return Vec::new();
        };
        load_recent_receipts_bounded(&self.cas_root, limit)
    }

    fn load_existing_manifests(cas_root: &Path) -> Vec<CasSnapshotManifest> {
        load_manifests_with_paths(cas_root)
            .into_iter()
            .map(|(_, m)| m)
            .collect()
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        format!("{:x}", hasher.finalize())
    }

    fn blob_path(&self, sha256: &str) -> PathBuf {
        self.cas_root.join("blobs").join(sha256)
    }

    /// Descriptor-relative workspace tree enumeration via `ConfinedWorkspaceDir::walk_regular_files_confined`
    /// (`dup` + `fdopendir` + `readdir` + `openat(O_NOFOLLOW)` + `st_dev == root_dev`). Zero `fs::read_dir` calls.
    fn collect_workspace_files(
        &self,
        confined: &ConfinedWorkspaceDir,
    ) -> Result<Vec<(String, u64)>, String> {
        confined.walk_regular_files_confined(
            14,
            MAX_CAS_TRACKED_FILES,
            self.max_single_blob_bytes,
            &|name: &str| {
                is_ignored_dir(name)
                    || name.contains(".heav3ns-cas-tmp-")
                    || matches!(name, ".build" | ".heav3ns" | ".codewhale" | ".joy-state")
            },
            &|rel: &str| {
                DeterministicSecretRedactor::classify_sensitive_path(
                    rel,
                    CredentialDenyScope::ModelContext,
                )
                .is_some()
            },
        )
    }

    fn scan_working_tree_hashes(
        &self,
        confined: &ConfinedWorkspaceDir,
    ) -> Result<BTreeMap<String, CasFileEntry>, String> {
        let mut tree = BTreeMap::new();
        for (rel, _) in self.collect_workspace_files(confined)? {
            match confined.inspect_leaf(&rel) {
                Ok(ConfinedLeafState::RegularFile(mut f, meta)) => {
                    if meta.len() > self.max_single_blob_bytes {
                        continue;
                    }
                    let (sha256, size) = stream_hash_opened_file(&mut f)?;
                    if size <= self.max_single_blob_bytes {
                        tree.insert(rel, CasFileEntry { sha256, size });
                    }
                }
                Ok(_) => continue,
                Err(e) if e.contains("CAS_CONFINEMENT_SYMLINK") => continue,
                Err(e) => return Err(e),
            }
        }
        Ok(tree)
    }

    fn find_manifest(&self, id: &str) -> Option<CasSnapshotManifest> {
        // C11-D1: Always consult authoritative on-disk validated manifests under lock; never serve evicted RAM cache.
        load_manifests_with_paths(&self.cas_root)
            .into_iter()
            .map(|(_, m)| m)
            .find(|s| s.id == id)
    }

    fn capture_snapshot_locked(
        &mut self,
        label: &str,
        turn_number: u64,
        lock: &CasLock,
    ) -> Result<String, String> {
        let empty: HashSet<&str> = HashSet::new();
        self.capture_snapshot_locked_with_pins(label, turn_number, &empty, &empty, true, lock)
    }

    fn capture_snapshot_locked_with_pins(
        &mut self,
        label: &str,
        turn_number: u64,
        extra_pins: &HashSet<&str>,
        pinned_manifests: &HashSet<&str>,
        reclaim_restore_journal: bool,
        lock: &CasLock,
    ) -> Result<String, String> {
        let blobs_dir = self.cas_root.join("blobs");
        let manifests_dir = self.cas_root.join("manifests");
        reject_if_symlink(&blobs_dir)?;
        reject_if_symlink(&manifests_dir)?;
        let confined = ConfinedWorkspaceDir::open(&self.workspace_root)?;
        if reclaim_restore_journal {
            // Propagate journal corruption / missing backup errors instead of capturing a torn workspace!
            recover_restore_tx_journal(&self.cas_root, Some(&confined))?;
        }
        let (mut manifests, _) = reconcile_cas_with_pins_locked(
            &self.cas_root,
            Some(&confined),
            MAX_STORED_SNAPSHOTS,
            extra_pins,
            pinned_manifests,
            false,
            lock,
        )?;

        // Hint map (rel -> size) from latest manifest ONLY for branch-predicting >64 KiB dedup checks;
        // NEVER trusted as identity (cryptographic SHA-256 always governs dedup).
        let latest_hints: HashMap<String, u64> = manifests
            .last()
            .map(|(_, m)| m.files.iter().map(|(k, v)| (k.clone(), v.size)).collect())
            .unwrap_or_default();

        let workspace_files = self.collect_workspace_files(&confined)?;
        // Exact JSON-escaped upper bound (handling 6x `\u00xx` control-byte & 2x `"`/`\` escapes)
        let json_escaped_max = |s: &str| -> u64 {
            s.chars()
                .map(|ch| {
                    if (ch as u32) < 0x20 {
                        6u64
                    } else if ch == '"' || ch == '\\' {
                        2u64
                    } else {
                        ch.len_utf8() as u64
                    }
                })
                .sum()
        };
        let est_manifest_bytes: u64 = 256u64
            .saturating_add(json_escaped_max(label))
            .saturating_add(
                workspace_files
                    .iter()
                    .map(|(rel, _)| json_escaped_max(rel).saturating_add(128))
                    .sum::<u64>(),
            );
        let mut ledger = CasBudgetLedger::new(
            committed_cas_bytes_locked(&self.cas_root, lock),
            self.max_cas_bytes,
        );

        struct StagedBatchGuard(Vec<(String, PathBuf, u64, u64)>);
        impl Drop for StagedBatchGuard {
            fn drop(&mut self) {
                for (_, path, _, _) in &self.0 {
                    let _ = fs::remove_file(path);
                }
            }
        }

        let mut staged_guard = StagedBatchGuard(Vec::new());
        let mut staged_hashes: HashSet<String> = HashSet::new();
        let mut files: BTreeMap<String, CasFileEntry> = BTreeMap::new();

        for (file_idx, (rel, initial_len)) in workspace_files.iter().enumerate() {
            let req_bound = max_staging_bytes_for(*initial_len);
            let tight_budget = !ledger.can_reserve(req_bound);

            // When budget is tight, first check whether this file is ALREADY validly deduplicated
            // (zero disk writes, zero eviction!) with full FileIdentity + confined path recheck!
            if tight_budget {
                let maybe_hashed = match confined.inspect_leaf(rel)? {
                    ConfinedLeafState::RegularFile(mut f, m_before)
                        if m_before.len() <= self.max_single_blob_bytes =>
                    {
                        let (h, sz) = stream_hash_opened_file(&mut f)?;
                        let same_meta = |a: &fs::Metadata, b: &fs::Metadata| -> bool {
                            let base_ok =
                                a.len() == b.len() && a.modified().ok() == b.modified().ok();
                            #[cfg(unix)]
                            {
                                use std::os::unix::fs::MetadataExt;
                                base_ok
                                    && a.dev() == b.dev()
                                    && a.ino() == b.ino()
                                    && a.ctime() == b.ctime()
                                    && a.ctime_nsec() == b.ctime_nsec()
                            }
                            #[cfg(not(unix))]
                            {
                                base_ok
                            }
                        };
                        let fd_ok = f
                            .metadata()
                            .ok()
                            .is_some_and(|m_after| same_meta(&m_before, &m_after));
                        let path_ok = matches!(confined.inspect_leaf(rel), Ok(ConfinedLeafState::RegularFile(_, m_path)) if same_meta(&m_before, &m_path));
                        if sz <= self.max_single_blob_bytes
                            && sz == m_before.len()
                            && fd_ok
                            && path_ok
                        {
                            Some((h, sz))
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let Some((sha256, size)) = maybe_hashed {
                    let dest = self.blob_path(&sha256);
                    let already_valid = staged_hashes.contains(&sha256)
                        || (dest.exists()
                            && validate_existing_blob_header(&dest, &sha256, size).is_ok());
                    if already_valid {
                        files.insert(rel.clone(), CasFileEntry { sha256, size });
                        continue;
                    }
                    // Genuinely new blob cannot fit in remaining budget: probe ALL remaining workspace files
                    // via zero-disk-write descriptor-confined streaming to compute exact sequential peak + manifest_len
                    // BEFORE evicting any committed non-baseline snapshot!
                    if manifests.len() > 1 {
                        let mut all_pins: HashSet<String> =
                            extra_pins.iter().map(|s| (*s).to_string()).collect();
                        for e in files.values() {
                            all_pins.insert(e.sha256.clone());
                        }
                        let mut running_staged = ledger.staged();
                        let mut seq_peak = running_staged;
                        let mut seen_new: HashSet<String> = staged_hashes.clone();
                        for (rem_rel, _) in &workspace_files[file_idx..] {
                            let probed = match confined.inspect_leaf(rem_rel) {
                                Ok(ConfinedLeafState::RegularFile(mut f, _)) => {
                                    probe_encoded_size_opened_file(
                                        &mut f,
                                        self.max_single_blob_bytes,
                                    )?
                                }
                                Ok(_) => None,
                                Err(e) if e.contains("CAS_CONFINEMENT_SYMLINK") => None,
                                Err(e) => return Err(e),
                            };
                            if let Some((h, raw_l, enc_bytes)) = probed {
                                all_pins.insert(h.clone());
                                let bp = self.blob_path(&h);
                                let valid_disk = bp.exists()
                                    && validate_existing_blob_header(&bp, &h, raw_l).is_ok();
                                if !valid_disk && seen_new.insert(h) {
                                    seq_peak = seq_peak.max(
                                        running_staged.saturating_add(max_staging_bytes_for(raw_l)),
                                    );
                                    running_staged = running_staged.saturating_add(enc_bytes);
                                }
                            }
                        }
                        let needed_for_room =
                            seq_peak.max(running_staged.saturating_add(est_manifest_bytes));
                        let pin_refs: HashSet<&str> = all_pins.iter().map(String::as_str).collect();
                        let new_committed = ensure_cas_budget_locked(
                            &self.cas_root,
                            needed_for_room,
                            self.max_cas_bytes,
                            &mut manifests,
                            &pin_refs,
                            pinned_manifests,
                            lock,
                        )?;
                        self.snapshots = manifests.iter().map(|(_, m)| m.clone()).collect();
                        ledger.set_committed(new_committed);
                    }
                }
            }

            let src_file = match confined.inspect_leaf(rel) {
                Ok(ConfinedLeafState::RegularFile(f, _)) => f,
                Ok(ConfinedLeafState::Absent) => continue,
                Ok(ConfinedLeafState::Symlink) => {
                    return Err(format!(
                        "CAS_SOURCE_MUTATED: '{rel}' became a symlink during capture"
                    ));
                }
                Ok(_) => continue,
                Err(e) => return Err(e),
            };
            let recheck = || match confined.inspect_leaf(rel) {
                Ok(ConfinedLeafState::RegularFile(_, meta)) => Ok(meta),
                Ok(ConfinedLeafState::Symlink) => Err(format!(
                    "CAS_SOURCE_MUTATED: '{rel}' replaced by symlink during capture"
                )),
                Ok(_) => Err(format!(
                    "CAS_SOURCE_MUTATED: '{rel}' vanished or changed type during capture"
                )),
                Err(e) => Err(format!(
                    "CAS_SOURCE_MUTATED: '{rel}' confinement recheck failed: {e}"
                )),
            };
            let hint_match = latest_hints.get(rel).copied() == Some(*initial_len) || tight_budget;
            let Some(ingested) = ingest_opened_file_streaming_budgeted(
                src_file,
                rel,
                &recheck,
                &blobs_dir,
                self.max_single_blob_bytes,
                &staged_hashes,
                hint_match,
                &mut ledger,
            )?
            else {
                continue;
            };
            if let Some(staged_path) = ingested.staged_path {
                staged_guard.0.push((
                    ingested.sha256.clone(),
                    staged_path,
                    ingested.encoded_disk_bytes,
                    ingested.raw_len,
                ));
                staged_hashes.insert(ingested.sha256.clone());
            }
            files.insert(
                rel.clone(),
                CasFileEntry {
                    sha256: ingested.sha256,
                    size: ingested.raw_len,
                },
            );
        }

        let ts = now_ms();
        let tree_digest =
            Self::sha256_hex(serde_json::to_string(&files).unwrap_or_default().as_bytes());
        let mut seq = 0u64;
        let mut id = format!("snap_{turn_number}_{}", &tree_digest[..8]);
        while manifests.iter().any(|(_, s)| s.id == id) {
            seq += 1;
            id = format!("snap_{turn_number}_{}_{seq}", &tree_digest[..8]);
        }
        let manifest = CasSnapshotManifest {
            id: id.clone(),
            label: label.to_string(),
            turn_number,
            timestamp_ms: ts,
            files,
        };
        let serialized = serde_json::to_string(&manifest)
            .map_err(|e| format!("CAS manifest serialization failed: {e}"))?;
        let manifest_len = serialized.len() as u64;

        let mut pinned_hashes: HashSet<&str> =
            manifest.files.values().map(|e| e.sha256.as_str()).collect();
        pinned_hashes.extend(extra_pins.iter().copied());

        if !ledger.can_reserve(manifest_len) {
            let needed_total = ledger.staged().saturating_add(manifest_len);
            let new_committed = ensure_cas_budget_locked(
                &self.cas_root,
                needed_total,
                self.max_cas_bytes,
                &mut manifests,
                &pinned_hashes,
                pinned_manifests,
                lock,
            )?;
            self.snapshots = manifests.iter().map(|(_, m)| m.clone()).collect();
            ledger.set_committed(new_committed);
        }
        let manifest_reserved = ledger.reserve(manifest_len)?;

        // Atomically publish staged objects without overwriting valid existing objects.
        let mut published_any = false;
        while let Some((sha256, staged_path, _, raw_len)) = staged_guard.0.pop() {
            let dest = self.blob_path(&sha256);
            if let Err(e) = reject_if_symlink(&dest) {
                let _ = fs::remove_file(&staged_path);
                ledger.release_reservation(manifest_reserved);
                let _ = gc_unreferenced_blobs_with_pins_locked(
                    &self.cas_root,
                    &manifests,
                    extra_pins,
                    lock,
                );
                return Err(e);
            }
            if dest.exists() && validate_existing_blob_header(&dest, &sha256, raw_len).is_ok() {
                let _ = fs::remove_file(&staged_path);
            } else {
                if let Err(e) = cas_fault_check("blob_publish_rename").and_then(|()| {
                    fs::rename(&staged_path, &dest)
                        .map_err(|err| format!("CAS blob publish failed for '{sha256}': {err}"))
                }) {
                    let _ = fs::remove_file(&staged_path);
                    ledger.release_reservation(manifest_reserved);
                    let _ = gc_unreferenced_blobs_with_pins_locked(
                        &self.cas_root,
                        &manifests,
                        extra_pins,
                        lock,
                    );
                    return Err(e);
                }
                published_any = true;
            }
        }
        if published_any {
            if let Err(e) =
                cas_fault_check("blob_dir_sync").and_then(|()| sync_dir_strict(&blobs_dir))
            {
                ledger.release_reservation(manifest_reserved);
                let _ = gc_unreferenced_blobs_with_pins_locked(
                    &self.cas_root,
                    &manifests,
                    extra_pins,
                    lock,
                );
                return Err(e);
            }
        }

        let manifest_path = manifests_dir.join(format!("{ts}_{id}.json"));
        if let Err(e) = reject_if_symlink(&manifest_path) {
            ledger.release_reservation(manifest_reserved);
            let _ = gc_unreferenced_blobs_with_pins_locked(
                &self.cas_root,
                &manifests,
                extra_pins,
                lock,
            );
            return Err(e);
        }
        static CAS_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let tmp_seq = CAS_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp_manifest = manifests_dir.join(format!(
            ".tmp_{ts}_{id}_{}_{tmp_seq}.json",
            std::process::id()
        ));
        let write_res = (|| -> Result<(), String> {
            use std::io::Write;
            cas_fault_check("manifest_create")?;
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp_manifest)
                .map_err(|e| format!("CAS manifest create failed: {e}"))?;
            f.write_all(serialized.as_bytes())
                .map_err(|e| format!("CAS manifest write failed: {e}"))?;
            f.sync_all()
                .map_err(|e| format!("CAS manifest sync failed: {e}"))?;
            cas_telemetry::record_file_sync();
            Ok(())
        })();
        if let Err(e) = write_res {
            let _ = fs::remove_file(&tmp_manifest);
            ledger.release_reservation(manifest_reserved);
            let _ = gc_unreferenced_blobs_with_pins_locked(
                &self.cas_root,
                &manifests,
                extra_pins,
                lock,
            );
            return Err(e);
        }
        if let Err(e) = cas_fault_check("manifest_publish_rename").and_then(|()| {
            fs::rename(&tmp_manifest, &manifest_path)
                .map_err(|err| format!("CAS manifest commit failed: {err}"))
        }) {
            let _ = fs::remove_file(&tmp_manifest);
            ledger.release_reservation(manifest_reserved);
            let _ = gc_unreferenced_blobs_with_pins_locked(
                &self.cas_root,
                &manifests,
                extra_pins,
                lock,
            );
            return Err(e);
        }
        cas_fault_check("manifest_dir_sync").and_then(|()| sync_dir_strict(&manifests_dir))?;
        ledger.release_reservation(manifest_reserved);
        ledger.clear_staged();

        manifests.push((manifest_path, manifest));
        let mut evicted_any = false;
        while manifests.len() > MAX_STORED_SNAPSHOTS {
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
                    evicted_any = true;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    manifests.remove(evict_idx);
                    evicted_any = true;
                }
                Err(_) => break, // NEVER remove from manifests or GC blobs if manifest unlink failed!
            }
        }
        if evicted_any {
            // Strict durability ordering: manifest removal MUST be durable in `manifests/` BEFORE unlinking orphan blobs!
            sync_dir_strict(&manifests_dir)?;
            let _ = gc_unreferenced_blobs_with_pins_locked(
                &self.cas_root,
                &manifests,
                extra_pins,
                lock,
            );
            sync_dir_strict(&blobs_dir)?;
        }
        self.snapshots = manifests.into_iter().map(|(_, m)| m).collect();
        Ok(id)
    }

    /// Descriptor-confined, WAL-ordered FSM one-pass restore/undo execution on a single pinned `ConfinedWorkspaceDir`.
    #[allow(clippy::too_many_arguments)]
    fn execute_one_pass_restore_tx(
        &mut self,
        confined: &ConfinedWorkspaceDir,
        pre_snap_label: &str,
        pre_snap_turn: u64,
        to_remove: &[String],
        to_restore: &[(String, CasFileEntry)],
        pinned_manifest_ids: &[String],
        extra_pinned_blobs: &[String],
        required_old_hashes: Option<&BTreeMap<String, Option<String>>>,
        lock: &CasLock,
    ) -> Result<Vec<String>, String> {
        let cas_root = self.cas_root.clone();
        let restore_specs: Vec<(String, String, u64)> = to_restore
            .iter()
            .map(|(rel, e)| (rel.clone(), e.sha256.clone(), e.size))
            .collect();
        let mut extra_pins_owned: Vec<String> =
            to_restore.iter().map(|(_, e)| e.sha256.clone()).collect();
        extra_pins_owned.extend(extra_pinned_blobs.iter().cloned());
        execute_confined_restore_tx(
            &cas_root,
            confined,
            to_remove,
            &restore_specs,
            required_old_hashes,
            || {
                let extra_pins: HashSet<&str> =
                    extra_pins_owned.iter().map(String::as_str).collect();
                let pinned_m: HashSet<&str> =
                    pinned_manifest_ids.iter().map(String::as_str).collect();
                self.capture_snapshot_locked_with_pins(
                    pre_snap_label,
                    pre_snap_turn,
                    &extra_pins,
                    &pinned_m,
                    false,
                    lock,
                )
                .map(|_| ())
            },
        )
    }
}

impl IWorkspaceSnapshotCas for WorkspaceSnapshotCas {
    fn capture_snapshot(&mut self, label: &str, turn_number: u64) -> Result<String, String> {
        let lock = acquire_cas_lock(&self.cas_root)?;
        self.capture_snapshot_locked(label, turn_number, &lock)
    }

    fn diff_between(
        &self,
        base_id: &str,
        target_id: Option<&str>,
    ) -> Result<(Vec<FileChangeReceipt>, String), String> {
        let (_lock, confined) = self.acquire_clean_shared_lock()?;
        let base = self
            .find_manifest(base_id)
            .ok_or_else(|| format!("Snapshot '{base_id}' not found"))?;
        let target_entries: BTreeMap<String, CasFileEntry> = if let Some(tid) = target_id {
            self.find_manifest(tid)
                .ok_or_else(|| format!("Target snapshot '{tid}' not found"))?
                .files
        } else {
            self.scan_working_tree_hashes(&confined)?
        };

        let mut all_paths: BTreeSet<String> = base.files.keys().cloned().collect();
        all_paths.extend(target_entries.keys().cloned());
        let mut receipts = Vec::new();
        let mut unified_chunks = Vec::new();

        for path in all_paths {
            let (b_entry, t_entry) = (base.files.get(&path), target_entries.get(&path));
            if let (Some(b), Some(t)) = (b_entry, t_entry) {
                if b.sha256 == t.sha256 {
                    continue;
                }
            }
            let old_bytes = match b_entry {
                Some(b) => {
                    if !is_valid_sha256_hex(&b.sha256) {
                        return Err(format!(
                            "CAS_MANIFEST_INVALID: invalid blob sha256 '{}' for '{path}'",
                            b.sha256
                        ));
                    }
                    Some(decode_blob_to_vec_bounded(
                        &self.blob_path(&b.sha256),
                        &b.sha256,
                        Some(b.size),
                        MAX_DIFF_TEXT_BYTES,
                    )?)
                }
                None => None,
            };
            let new_bytes = match t_entry {
                Some(t) if target_id.is_some() => {
                    if !is_valid_sha256_hex(&t.sha256) {
                        return Err(format!(
                            "CAS_MANIFEST_INVALID: invalid blob sha256 '{}' for '{path}'",
                            t.sha256
                        ));
                    }
                    Some(decode_blob_to_vec_bounded(
                        &self.blob_path(&t.sha256),
                        &t.sha256,
                        Some(t.size),
                        MAX_DIFF_TEXT_BYTES,
                    )?)
                }
                Some(_) => confined.read_regular_file_bounded(&path, MAX_DIFF_TEXT_BYTES)?,
                None => None,
            };
            let old_str = old_bytes
                .as_deref()
                .map(String::from_utf8_lossy)
                .unwrap_or_default();
            let new_str = new_bytes
                .as_deref()
                .map(String::from_utf8_lossy)
                .unwrap_or_default();
            let (added, removed) = count_diff_line_stats(&old_str, &new_str);
            unified_chunks.push(render_unified_diff(&path, &old_str, &new_str));
            let (kind, after_hash) = match (b_entry, t_entry) {
                (None, Some(t)) => (
                    "added",
                    crate::plumbing::text_tokens::safe_utf8_prefix(&t.sha256, 8).to_string(),
                ),
                (Some(_), None) => ("deleted", "00000000".to_string()),
                (Some(_), Some(t)) => (
                    "modified",
                    crate::plumbing::text_tokens::safe_utf8_prefix(&t.sha256, 8).to_string(),
                ),
                (None, None) => continue,
            };
            receipts.push(FileChangeReceipt {
                path,
                kind: kind.to_string(),
                lines_added: added,
                lines_removed: removed,
                after_hash,
            });
        }
        Ok((receipts, unified_chunks.join("\n")))
    }

    fn undo_turn_changes(
        &mut self,
        pre_turn_id: &str,
        post_turn_id: &str,
        force: bool,
    ) -> Result<Vec<String>, String> {
        let lock = acquire_cas_lock(&self.cas_root)?;
        let confined = ConfinedWorkspaceDir::open(&self.workspace_root)?;
        recover_restore_tx_journal(&self.cas_root, Some(&confined))?;
        let pre = self
            .find_manifest(pre_turn_id)
            .ok_or_else(|| format!("Pre-turn snapshot '{pre_turn_id}' not found"))?;
        let post = self
            .find_manifest(post_turn_id)
            .ok_or_else(|| format!("Post-turn snapshot '{post_turn_id}' not found"))?;

        let mut touched_paths = BTreeSet::new();
        for p in pre.files.keys().chain(post.files.keys()) {
            if pre.files.get(p).map(|e| e.sha256.as_str())
                != post.files.get(p).map(|e| e.sha256.as_str())
            {
                touched_paths.insert(p.clone());
            }
        }
        if touched_paths.is_empty() {
            return Ok(Vec::new());
        }

        let mut required_old: BTreeMap<String, Option<String>> = BTreeMap::new();
        if !force {
            for rel in &touched_paths {
                required_old.insert(rel.clone(), post.files.get(rel).map(|e| e.sha256.clone()));
                let disk_sha = match confined.inspect_leaf(rel) {
                    Ok(ConfinedLeafState::RegularFile(mut f, _)) => {
                        Some(stream_hash_opened_file(&mut f)?.0)
                    }
                    Ok(ConfinedLeafState::Absent) => None,
                    Ok(ConfinedLeafState::Symlink) => {
                        return Err(format!(
                            "WouldBlock: '{rel}' is or traverses a symlink; refusing CAS undo."
                        ));
                    }
                    Err(e) if e.contains("CAS_CONFINEMENT_SYMLINK") => {
                        return Err(format!(
                            "WouldBlock: '{rel}' is or traverses a symlink; refusing CAS undo."
                        ));
                    }
                    Ok(_) => None,
                    Err(e) => return Err(e),
                };
                match (post.files.get(rel), disk_sha) {
                    (Some(expected), Some(actual_sha)) if actual_sha != expected.sha256 => {
                        return Err(format!("WouldBlock: '{rel}' was modified after the turn completed. Use `/undo --force` or `/restore {pre_turn_id}` to overwrite external edits."));
                    }
                    (None, Some(_)) => {
                        return Err(format!("WouldBlock: '{rel}' was re-created externally after the turn deleted it. Use `/undo --force` to overwrite."));
                    }
                    (Some(_), None) => {
                        return Err(format!("WouldBlock: '{rel}' was deleted externally after the turn modified it. Use `/undo --force` to restore anyway."));
                    }
                    _ => {}
                }
            }
        }

        let mut to_restore = Vec::new();
        let mut to_remove = Vec::new();
        for rel in touched_paths {
            if let Some(pre_entry) = pre.files.get(&rel) {
                to_restore.push((rel, pre_entry.clone()));
            } else {
                to_remove.push(rel);
            }
        }

        let pinned_ids = vec![pre.id.clone(), post.id.clone()];
        let pinned_blobs: Vec<String> = pre
            .files
            .values()
            .chain(post.files.values())
            .map(|e| e.sha256.clone())
            .collect();
        self.execute_one_pass_restore_tx(
            &confined,
            &format!("pre-undo:{post_turn_id}"),
            post.turn_number,
            &to_remove,
            &to_restore,
            &pinned_ids,
            &pinned_blobs,
            if force { None } else { Some(&required_old) },
            &lock,
        )
    }

    fn restore_full_snapshot(&mut self, snapshot_id: &str) -> Result<Vec<String>, String> {
        let lock = acquire_cas_lock(&self.cas_root)?;
        let confined = ConfinedWorkspaceDir::open(&self.workspace_root)?;
        recover_restore_tx_journal(&self.cas_root, Some(&confined))?;
        let target = self
            .find_manifest(snapshot_id)
            .ok_or_else(|| format!("Snapshot '{snapshot_id}' not found"))?;
        let live = self.scan_working_tree_hashes(&confined)?;

        let mut to_restore: Vec<(String, CasFileEntry)> = Vec::new();
        for (rel, t_entry) in &target.files {
            if live
                .get(rel)
                .map(|l| l.sha256 != t_entry.sha256)
                .unwrap_or(true)
            {
                to_restore.push((rel.clone(), t_entry.clone()));
            }
        }
        let mut to_remove: Vec<String> = Vec::new();
        for rel in live.keys() {
            if !target.files.contains_key(rel) {
                to_remove.push(rel.clone());
            }
        }

        let pinned_ids = vec![target.id.clone()];
        let pinned_blobs: Vec<String> = target.files.values().map(|e| e.sha256.clone()).collect();
        self.execute_one_pass_restore_tx(
            &confined,
            &format!("pre-restore:{snapshot_id}"),
            target.turn_number,
            &to_remove,
            &to_restore,
            &pinned_ids,
            &pinned_blobs,
            None,
            &lock,
        )
    }
}
