// [LAYER: INFRASTRUCTURE]
//! Durable single-tenant `D1Ledger` using the GALXAI WAL + Streaming Snapshot Compaction kernel.
//!
//! Hardened against OOM and disk corruption:
//! - Streams `ledger.snapshot.json` (plain or transparent gzip) and `ledger.wal.jsonl` line-by-line
//!   on `open()` without allocating multi-GB full-file buffers in RAM.
//! - Uses zero-clone borrowed `SnapshotView<'a>` streaming serialization directly to disk through
//!   a `BufWriter` (+ fast gzip compression for large corpora), eliminating the 2x state clone and
//!   pretty-printed `Vec<u8>` RAM spikes.
//! - Uses atomic WAL segment sealing (`ledger.wal.sealed.jsonl`) + O(1) atomic hard-link `.bak`
//!   rotation + parent-directory `fsync` so no committed WAL entry can ever be truncated or lost
//!   on crash, OOM, or power loss.
//! - Uses OS-level `flock(2)` via `DiskFileLock` so long-running compactions can never be broken
//!   by stale-lock deletion races.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::{
    Cart, FabricError, MediaAssetRecord, Order, Product, Promotion, StoreConfig, UserAccount,
    UserSession,
};
use crate::infrastructure::r2_coherence::{
    acquire_lock_at, atomic_backup_existing, cleanup_stale_temp_files, disk_free_bytes, fsync_dir,
    DiskFileLock, TempFileGuard,
};
use crate::plumbing::sync::SharedState;

const DEFAULT_WAL_COMPACTION_THRESHOLD: usize = 250;
const DEFAULT_WAL_QUEUE_CAP: usize = 1024;
const DEFAULT_WAL_QUEUE_TIMEOUT_MS: u64 = 10_000;
const DEFAULT_MIN_FREE_DISK_BYTES: u64 = 256 * 1024 * 1024; // 256 MiB safety floor
const AUTO_GZIP_MEDIA_THRESHOLD: usize = 100;
const STREAM_BUF_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, Default, Serialize)]
pub struct PersistenceStats {
    pub durability_mode: String,
    pub queue_depth: usize,
    pub queue_cap: usize,
    pub commit_latency_us_total: u64,
    pub last_commit_latency_us: u64,
    pub wal_append_us_total: u64,
    pub wal_sync_us_total: u64,
    pub compaction_us_total: u64,
    pub compaction_in_progress: bool,
    pub compactions: u64,
    pub wal_records: u64,
    pub wal_bytes: u64,
    pub replayed_records: u64,
    pub truncated_torn_tail_bytes: u64,
    pub rejected_queue_full: u64,
    pub rejected_timeout: u64,
    pub worker_errors: u64,
    pub authoritative_seq: u64,
    pub ewma_commit_us: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct LedgerDiskInspection {
    pub ledger_dir: String,
    pub snapshot_exists: bool,
    pub snapshot_bytes: u64,
    pub snapshot_compressed: bool,
    pub backup_exists: bool,
    pub backup_bytes: u64,
    pub wal_exists: bool,
    pub wal_bytes: u64,
    pub sealed_wal_exists: bool,
    pub sealed_wal_bytes: u64,
    pub orphan_temp_files: usize,
    pub disk_free_bytes: Option<u64>,
}

#[derive(Debug, Default)]
pub(crate) struct PersistenceMetrics {
    pub queue_depth: AtomicUsize,
    pub queue_cap: AtomicUsize,
    pub commit_latency_us_total: AtomicU64,
    pub last_commit_latency_us: AtomicU64,
    pub wal_append_us_total: AtomicU64,
    pub wal_sync_us_total: AtomicU64,
    pub compaction_us_total: AtomicU64,
    pub compaction_in_progress: AtomicBool,
    pub compactions: AtomicU64,
    pub wal_records: AtomicU64,
    pub wal_bytes: AtomicU64,
    pub replayed_records: AtomicU64,
    pub truncated_torn_tail_bytes: AtomicU64,
    pub rejected_queue_full: AtomicU64,
    pub rejected_timeout: AtomicU64,
    pub worker_errors: AtomicU64,
    pub authoritative_seq: AtomicU64,
    pub ewma_commit_us: AtomicU64,
}

impl PersistenceMetrics {
    fn snapshot(&self, durability_mode: &str) -> PersistenceStats {
        PersistenceStats {
            durability_mode: durability_mode.to_string(),
            queue_depth: self.queue_depth.load(Ordering::Relaxed),
            queue_cap: self.queue_cap.load(Ordering::Relaxed),
            commit_latency_us_total: self.commit_latency_us_total.load(Ordering::Relaxed),
            last_commit_latency_us: self.last_commit_latency_us.load(Ordering::Relaxed),
            wal_append_us_total: self.wal_append_us_total.load(Ordering::Relaxed),
            wal_sync_us_total: self.wal_sync_us_total.load(Ordering::Relaxed),
            compaction_us_total: self.compaction_us_total.load(Ordering::Relaxed),
            compaction_in_progress: self.compaction_in_progress.load(Ordering::Relaxed),
            compactions: self.compactions.load(Ordering::Relaxed),
            wal_records: self.wal_records.load(Ordering::Relaxed),
            wal_bytes: self.wal_bytes.load(Ordering::Relaxed),
            replayed_records: self.replayed_records.load(Ordering::Relaxed),
            truncated_torn_tail_bytes: self.truncated_torn_tail_bytes.load(Ordering::Relaxed),
            rejected_queue_full: self.rejected_queue_full.load(Ordering::Relaxed),
            rejected_timeout: self.rejected_timeout.load(Ordering::Relaxed),
            worker_errors: self.worker_errors.load(Ordering::Relaxed),
            authoritative_seq: self.authoritative_seq.load(Ordering::Relaxed),
            ewma_commit_us: self.ewma_commit_us.load(Ordering::Relaxed),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LedgerState {
    pub store_config: StoreConfig,
    pub products: HashMap<String, Product>,
    pub carts: HashMap<String, Cart>,
    pub orders: HashMap<String, Order>,
    #[serde(default)]
    pub order_number_index: HashMap<String, String>,
    pub promotions: HashMap<String, Promotion>,
    pub users: HashMap<String, UserAccount>,
    #[serde(default)]
    pub email_index: HashMap<String, String>,
    pub sessions: HashMap<String, UserSession>,
    #[serde(default)]
    pub media_assets: HashMap<String, MediaAssetRecord>,
    #[serde(default)]
    pub media_content_hash_index: HashMap<String, String>,
    #[serde(default)]
    pub committed_tx_outcomes: HashMap<String, String>,
    #[serde(default)]
    pub last_applied_seq: u64,
    #[serde(default)]
    pub compacted_seq: u64,
}

/// Zero-clone borrowed serialization view of `LedgerState` so snapshot compaction
/// streams directly to disk without cloning multi-GB `media_assets` maps in RAM.
#[derive(Serialize)]
struct SnapshotView<'a> {
    store_config: &'a StoreConfig,
    products: &'a HashMap<String, Product>,
    carts: &'a HashMap<String, Cart>,
    orders: &'a HashMap<String, Order>,
    order_number_index: &'a HashMap<String, String>,
    promotions: &'a HashMap<String, Promotion>,
    users: &'a HashMap<String, UserAccount>,
    email_index: &'a HashMap<String, String>,
    sessions: &'a HashMap<String, UserSession>,
    media_assets: &'a HashMap<String, MediaAssetRecord>,
    media_content_hash_index: &'a HashMap<String, String>,
    committed_tx_outcomes: &'a HashMap<String, String>,
    last_applied_seq: u64,
    compacted_seq: u64,
}

impl<'a> From<&'a LedgerState> for SnapshotView<'a> {
    fn from(s: &'a LedgerState) -> Self {
        Self {
            store_config: &s.store_config,
            products: &s.products,
            carts: &s.carts,
            orders: &s.orders,
            order_number_index: &s.order_number_index,
            promotions: &s.promotions,
            users: &s.users,
            email_index: &s.email_index,
            sessions: &s.sessions,
            media_assets: &s.media_assets,
            media_content_hash_index: &s.media_content_hash_index,
            committed_tx_outcomes: &s.committed_tx_outcomes,
            last_applied_seq: s.last_applied_seq,
            compacted_seq: s.compacted_seq,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum LedgerWalEntry {
    UpdateStoreConfig {
        seq: u64,
        config: StoreConfig,
    },
    UpsertProduct {
        seq: u64,
        product: Product,
    },
    DeleteProduct {
        seq: u64,
        product_id: String,
    },
    UpsertCart {
        seq: u64,
        cart: Cart,
    },
    DeleteCart {
        seq: u64,
        owner_key: String,
    },
    MergeCarts {
        seq: u64,
        user_cart: Cart,
        guest_owner_key: String,
    },
    RecordCheckout {
        seq: u64,
        order: Order,
        cart_owner_key: String,
        promo_code: Option<String>,
        idempotency_key: Option<String>,
    },
    UpsertOrder {
        seq: u64,
        order: Order,
    },
    CancelOrderRestoreStock {
        seq: u64,
        order: Order,
    },
    UpsertPromotion {
        seq: u64,
        promotion: Promotion,
    },
    UpsertUser {
        seq: u64,
        user: UserAccount,
    },
    UpsertSession {
        seq: u64,
        session: UserSession,
    },
    DeleteSession {
        seq: u64,
        token_hash: String,
    },
    RevokeUserSessions {
        seq: u64,
        user_id: String,
    },
    UpsertMediaAsset {
        seq: u64,
        asset: MediaAssetRecord,
    },
    UpsertMediaAssetBatch {
        seq: u64,
        assets: Vec<MediaAssetRecord>,
    },
    DeleteMediaAsset {
        seq: u64,
        image_id: String,
    },
}

impl LedgerWalEntry {
    pub fn seq(&self) -> u64 {
        match self {
            Self::UpdateStoreConfig { seq, .. }
            | Self::UpsertProduct { seq, .. }
            | Self::DeleteProduct { seq, .. }
            | Self::UpsertCart { seq, .. }
            | Self::DeleteCart { seq, .. }
            | Self::MergeCarts { seq, .. }
            | Self::RecordCheckout { seq, .. }
            | Self::UpsertOrder { seq, .. }
            | Self::CancelOrderRestoreStock { seq, .. }
            | Self::UpsertPromotion { seq, .. }
            | Self::UpsertUser { seq, .. }
            | Self::UpsertSession { seq, .. }
            | Self::DeleteSession { seq, .. }
            | Self::RevokeUserSessions { seq, .. }
            | Self::UpsertMediaAsset { seq, .. }
            | Self::UpsertMediaAssetBatch { seq, .. }
            | Self::DeleteMediaAsset { seq, .. } => *seq,
        }
    }

    pub fn apply(&self, state: &mut LedgerState) {
        match self {
            Self::UpdateStoreConfig { seq, config } => {
                state.store_config = config.clone();
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
            Self::UpsertProduct { seq, product } => {
                state.products.insert(product.id.clone(), product.clone());
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
            Self::DeleteProduct { seq, product_id } => {
                state.products.remove(product_id);
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
            Self::UpsertCart { seq, cart } => {
                state.carts.insert(cart.owner_key.clone(), cart.clone());
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
            Self::DeleteCart { seq, owner_key } => {
                state.carts.remove(owner_key);
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
            Self::MergeCarts {
                seq,
                user_cart,
                guest_owner_key,
            } => {
                state
                    .carts
                    .insert(user_cart.owner_key.clone(), user_cart.clone());
                state.carts.remove(guest_owner_key);
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
            Self::RecordCheckout {
                seq,
                order,
                cart_owner_key,
                promo_code,
                idempotency_key,
            } => {
                for item in &order.items {
                    if let Some(prod) = state.products.get_mut(&item.product_id) {
                        prod.stock_quantity = prod.stock_quantity.saturating_sub(item.quantity);
                        prod.updated_at = order.created_at;
                    }
                }
                if let Some(code) = promo_code {
                    if let Some(promo) = state.promotions.get_mut(&code.to_ascii_uppercase()) {
                        promo.uses_count = promo.uses_count.saturating_add(1);
                    }
                }
                if let Some(idem) = idempotency_key {
                    state
                        .committed_tx_outcomes
                        .insert(idem.clone(), order.id.clone());
                }
                state
                    .order_number_index
                    .insert(order.order_number.clone(), order.id.clone());
                state.orders.insert(order.id.clone(), order.clone());
                state.carts.remove(cart_owner_key);
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
            Self::UpsertOrder { seq, order } => {
                state
                    .order_number_index
                    .insert(order.order_number.clone(), order.id.clone());
                state.orders.insert(order.id.clone(), order.clone());
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
            Self::CancelOrderRestoreStock { seq, order } => {
                for item in &order.items {
                    if let Some(prod) = state.products.get_mut(&item.product_id) {
                        prod.stock_quantity = prod.stock_quantity.saturating_add(item.quantity);
                        prod.updated_at = order.updated_at;
                    }
                }
                state
                    .order_number_index
                    .insert(order.order_number.clone(), order.id.clone());
                state.orders.insert(order.id.clone(), order.clone());
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
            Self::UpsertPromotion { seq, promotion } => {
                state
                    .promotions
                    .insert(promotion.code.to_ascii_uppercase(), promotion.clone());
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
            Self::UpsertUser { seq, user } => {
                state
                    .email_index
                    .insert(user.email.to_ascii_lowercase(), user.id.clone());
                state.users.insert(user.id.clone(), user.clone());
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
            Self::UpsertSession { seq, session } => {
                state
                    .sessions
                    .insert(session.token_hash.clone(), session.clone());
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
            Self::DeleteSession { seq, token_hash } => {
                state.sessions.remove(token_hash);
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
            Self::RevokeUserSessions { seq, user_id } => {
                state.sessions.retain(|_, s| s.user_id != *user_id);
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
            Self::UpsertMediaAsset { seq, asset } => {
                if let Some(ref hash) = asset.file_metadata.content_hash {
                    state
                        .media_content_hash_index
                        .insert(hash.clone(), asset.image_id.clone());
                }
                state
                    .media_assets
                    .insert(asset.image_id.clone(), asset.clone());
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
            Self::UpsertMediaAssetBatch { seq, assets } => {
                for asset in assets {
                    if let Some(ref hash) = asset.file_metadata.content_hash {
                        state
                            .media_content_hash_index
                            .insert(hash.clone(), asset.image_id.clone());
                    }
                    state
                        .media_assets
                        .insert(asset.image_id.clone(), asset.clone());
                }
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
            Self::DeleteMediaAsset { seq, image_id } => {
                if let Some(removed) = state.media_assets.remove(image_id) {
                    if let Some(ref hash) = removed.file_metadata.content_hash {
                        state.media_content_hash_index.remove(hash);
                    }
                }
                state.last_applied_seq = (*seq).max(state.last_applied_seq);
            }
        }
    }
}

enum WalWorkerMsg {
    Append {
        entry: Box<LedgerWalEntry>,
        reply: mpsc::SyncSender<Result<(), FabricError>>,
    },
    Barrier {
        reply: mpsc::SyncSender<()>,
    },
    Shutdown,
}

struct WalWorkerHandle {
    tx: SyncSender<WalWorkerMsg>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for WalWorkerHandle {
    fn drop(&mut self) {
        let _ = self.tx.try_send(WalWorkerMsg::Shutdown);
        if let Ok(mut guard) = self.join.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }
}

fn configured_compaction_threshold() -> usize {
    std::env::var("DREAMBEES_WAL_COMPACTION_THRESHOLD")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(DEFAULT_WAL_COMPACTION_THRESHOLD)
}

fn configured_auto_compact_enabled() -> bool {
    !matches!(
        std::env::var("DREAMBEES_AUTO_COMPACT")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "0" | "false" | "no" | "off"
    )
}

fn configured_min_free_disk_bytes() -> u64 {
    std::env::var("DREAMBEES_MIN_FREE_DISK_MB")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(|mb| mb.saturating_mul(1024 * 1024))
        .unwrap_or(DEFAULT_MIN_FREE_DISK_BYTES)
}

fn should_compress_snapshot(state: &LedgerState) -> bool {
    match std::env::var("DREAMBEES_SNAPSHOT_COMPRESSION")
        .unwrap_or_else(|_| "auto".to_string())
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "none" | "plain" | "0" | "false" => false,
        "gzip" | "gz" | "1" | "true" => true,
        _ => {
            state.media_assets.len() >= AUTO_GZIP_MEDIA_THRESHOLD
                || state.products.len() >= 500
                || state.orders.len() >= 500
        }
    }
}

fn is_gzip_file(path: &Path) -> bool {
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 2];
    std::io::Read::read_exact(&mut f, &mut magic).is_ok() && magic == [0x1f, 0x8b]
}

/// Streams a `LedgerState` snapshot from disk (auto-detecting gzip vs plain JSON)
/// using a 256 KiB buffer instead of reading multi-GB files into a single heap `String`.
fn load_snapshot_streaming(path: &Path) -> Result<LedgerState, FabricError> {
    let file = File::open(path)
        .map_err(|e| FabricError::Internal(format!("failed to open ledger snapshot: {e}")))?;
    let mut reader = BufReader::with_capacity(STREAM_BUF_BYTES, file);
    let prefix = reader
        .fill_buf()
        .map_err(|e| FabricError::Internal(format!("failed to peek ledger snapshot: {e}")))?;
    let gzip = prefix.len() >= 2 && prefix[0] == 0x1f && prefix[1] == 0x8b;

    if gzip {
        let decoder = GzDecoder::new(reader);
        serde_json::from_reader(decoder)
            .map_err(|e| FabricError::Internal(format!("corrupt gzip ledger snapshot JSON: {e}")))
    } else {
        serde_json::from_reader(reader)
            .map_err(|e| FabricError::Internal(format!("corrupt ledger snapshot JSON: {e}")))
    }
}

/// Streams a WAL JSONL file line-by-line, applying entries with `seq > state.last_applied_seq`
/// and truncating any torn/corrupted tail in place without loading the whole file into RAM.
fn replay_wal_streaming(
    wal_path: &Path,
    loaded_state: &mut LedgerState,
) -> Result<(u64, u64, u64), FabricError> {
    if !wal_path.exists() {
        return Ok((0, 0, 0));
    }
    let file_len = fs::metadata(wal_path)
        .map_err(|e| FabricError::Internal(format!("failed to stat WAL: {e}")))?
        .len();
    if file_len == 0 {
        return Ok((0, 0, 0));
    }

    let mut replayed = 0u64;
    let mut last_good_end = 0u64;
    let mut offset = 0u64;

    {
        let file = File::open(wal_path)
            .map_err(|e| FabricError::Internal(format!("failed to open ledger WAL: {e}")))?;
        let mut reader = BufReader::with_capacity(STREAM_BUF_BYTES, file);
        let mut buf: Vec<u8> = Vec::with_capacity(64 * 1024);

        loop {
            buf.clear();
            let n = reader
                .read_until(b'\n', &mut buf)
                .map_err(|e| FabricError::Internal(format!("failed to read ledger WAL: {e}")))?;
            if n == 0 {
                break;
            }
            let ended_with_nl = buf.ends_with(b"\n");
            let Ok(line_str) = std::str::from_utf8(&buf) else {
                // Invalid UTF-8 tail from mid-write crash
                break;
            };
            let trimmed = line_str.trim();
            if trimmed.is_empty() {
                if !ended_with_nl {
                    break;
                }
                offset += n as u64;
                last_good_end = offset;
                continue;
            }
            if !ended_with_nl {
                // Torn tail without trailing newline
                break;
            }
            match serde_json::from_str::<LedgerWalEntry>(trimmed) {
                Ok(entry) => {
                    if entry.seq() > loaded_state.last_applied_seq {
                        entry.apply(loaded_state);
                        replayed += 1;
                    }
                    offset += n as u64;
                    last_good_end = offset;
                }
                Err(_) => {
                    // Torn/corrupted JSON tail
                    break;
                }
            }
            // Release oversized scratch buffer after huge batch lines
            if buf.capacity() > 4 * 1024 * 1024 {
                buf = Vec::with_capacity(64 * 1024);
            }
        }
    }

    let mut truncated_bytes = 0u64;
    if last_good_end < file_len {
        truncated_bytes = file_len - last_good_end;
        let file = OpenOptions::new()
            .write(true)
            .open(wal_path)
            .map_err(|e| FabricError::Internal(format!("failed to open WAL for truncate: {e}")))?;
        file.set_len(last_good_end)
            .and_then(|_| file.sync_all())
            .map_err(|e| FabricError::Internal(format!("failed to truncate torn WAL tail: {e}")))?;
    }

    Ok((replayed, last_good_end, truncated_bytes))
}

#[derive(Clone)]
pub struct D1Ledger {
    pub(crate) state: SharedState<LedgerState>,
    tx_lock: Arc<Mutex<()>>,
    next_seq: Arc<AtomicU64>,
    metrics: Arc<PersistenceMetrics>,
    auto_compact: Arc<AtomicBool>,
    root_dir: Option<PathBuf>,
    wal_worker: Option<Arc<WalWorkerHandle>>,
    _dir_lock: Option<Arc<DiskFileLock>>,
}

impl Default for D1Ledger {
    fn default() -> Self {
        Self::new()
    }
}

impl D1Ledger {
    pub fn new() -> Self {
        let metrics = Arc::new(PersistenceMetrics::default());
        metrics
            .queue_cap
            .store(DEFAULT_WAL_QUEUE_CAP, Ordering::Relaxed);
        Self {
            state: SharedState::default(),
            tx_lock: Arc::new(Mutex::new(())),
            next_seq: Arc::new(AtomicU64::new(1)),
            metrics,
            auto_compact: Arc::new(AtomicBool::new(configured_auto_compact_enabled())),
            root_dir: None,
            wal_worker: None,
            _dir_lock: None,
        }
    }

    /// Inspects on-disk D1 ledger files without loading the ledger state into RAM.
    pub fn inspect_on_disk(root_dir: impl AsRef<Path>) -> LedgerDiskInspection {
        let dir = root_dir.as_ref();
        let snapshot_path = dir.join("ledger.snapshot.json");
        let bak_path = dir.join("ledger.snapshot.json.bak");
        let wal_path = dir.join("ledger.wal.jsonl");
        let sealed_path = dir.join("ledger.wal.sealed.jsonl");

        let orphan_temp_files = fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|e| {
                        e.file_name()
                            .to_str()
                            .map(|n| {
                                n.starts_with('.')
                                    && (n.contains(".tmp.") || n.contains(".baklink."))
                            })
                            .unwrap_or(false)
                    })
                    .count()
            })
            .unwrap_or(0);

        LedgerDiskInspection {
            ledger_dir: dir.display().to_string(),
            snapshot_exists: snapshot_path.exists(),
            snapshot_bytes: fs::metadata(&snapshot_path).map(|m| m.len()).unwrap_or(0),
            snapshot_compressed: snapshot_path.exists() && is_gzip_file(&snapshot_path),
            backup_exists: bak_path.exists(),
            backup_bytes: fs::metadata(&bak_path).map(|m| m.len()).unwrap_or(0),
            wal_exists: wal_path.exists(),
            wal_bytes: fs::metadata(&wal_path).map(|m| m.len()).unwrap_or(0),
            sealed_wal_exists: sealed_path.exists(),
            sealed_wal_bytes: fs::metadata(&sealed_path).map(|m| m.len()).unwrap_or(0),
            orphan_temp_files,
            disk_free_bytes: disk_free_bytes(dir),
        }
    }

    pub fn open(root_dir: impl Into<PathBuf>) -> Result<Self, FabricError> {
        let dir = root_dir.into();
        fs::create_dir_all(&dir)
            .map_err(|e| FabricError::BadRequest(format!("failed to create ledger dir: {e}")))?;
        let dir_lock = Arc::new(acquire_lock_at(&dir.join("ledger.lock"), 5_000)?);

        // We hold the exclusive OS-level flock on `ledger.lock`, so any `.tmp.*` or `.baklink.*`
        // files in this directory are guaranteed orphaned from a prior interrupted process.
        let _ = cleanup_stale_temp_files(&dir, Duration::ZERO);

        let metrics = Arc::new(PersistenceMetrics::default());
        metrics
            .queue_cap
            .store(DEFAULT_WAL_QUEUE_CAP, Ordering::Relaxed);

        let snapshot_path = dir.join("ledger.snapshot.json");
        let snapshot_bak_path = dir.join("ledger.snapshot.json.bak");
        let sealed_wal_path = dir.join("ledger.wal.sealed.jsonl");
        let wal_path = dir.join("ledger.wal.jsonl");

        let mut loaded_state = if snapshot_path.exists() {
            match load_snapshot_streaming(&snapshot_path) {
                Ok(s) => s,
                Err(_) if snapshot_bak_path.exists() => load_snapshot_streaming(&snapshot_bak_path)
                    .map_err(|e| {
                        FabricError::Internal(format!("corrupt backup ledger snapshot: {e}"))
                    })?,
                Err(e) => {
                    return Err(FabricError::Internal(format!(
                        "corrupt ledger snapshot JSON and no valid backup: {e}"
                    )));
                }
            }
        } else if snapshot_bak_path.exists() {
            load_snapshot_streaming(&snapshot_bak_path)?
        } else {
            LedgerState::default()
        };

        // Rebuild transient lookup indexes if missing
        for (id, order) in &loaded_state.orders {
            loaded_state
                .order_number_index
                .entry(order.order_number.clone())
                .or_insert_with(|| id.clone());
        }
        for (id, user) in &loaded_state.users {
            loaded_state
                .email_index
                .entry(user.email.to_ascii_lowercase())
                .or_insert_with(|| id.clone());
        }
        for (id, asset) in &loaded_state.media_assets {
            if let Some(ref hash) = asset.file_metadata.content_hash {
                loaded_state
                    .media_content_hash_index
                    .entry(hash.clone())
                    .or_insert_with(|| id.clone());
            }
        }

        // Replay sealed WAL first (if a previous process crashed mid-compaction), then live WAL.
        let (sealed_replayed, sealed_bytes, sealed_torn) =
            replay_wal_streaming(&sealed_wal_path, &mut loaded_state)?;
        if sealed_wal_path.exists() && sealed_replayed == 0 {
            // Snapshot already contains everything in the sealed WAL; clean it up safely.
            let _ = fs::remove_file(&sealed_wal_path);
            fsync_dir(&dir);
        }

        let (live_replayed, live_bytes, live_torn) =
            replay_wal_streaming(&wal_path, &mut loaded_state)?;

        let total_replayed = sealed_replayed + live_replayed;
        let total_torn = sealed_torn + live_torn;
        let total_wal_bytes = if sealed_wal_path.exists() {
            sealed_bytes + live_bytes
        } else {
            live_bytes
        };

        metrics
            .truncated_torn_tail_bytes
            .store(total_torn, Ordering::Relaxed);
        metrics.wal_bytes.store(total_wal_bytes, Ordering::Relaxed);
        metrics.wal_records.store(total_replayed, Ordering::Relaxed);
        metrics
            .replayed_records
            .store(total_replayed, Ordering::Relaxed);

        let start_seq = loaded_state.last_applied_seq.saturating_add(1);
        metrics
            .authoritative_seq
            .store(loaded_state.last_applied_seq, Ordering::Relaxed);

        let worker = Self::spawn_wal_worker(wal_path, Arc::clone(&metrics))?;

        Ok(Self {
            state: SharedState::new(loaded_state),
            tx_lock: Arc::new(Mutex::new(())),
            next_seq: Arc::new(AtomicU64::new(start_seq)),
            metrics,
            auto_compact: Arc::new(AtomicBool::new(configured_auto_compact_enabled())),
            root_dir: Some(dir),
            wal_worker: Some(Arc::new(worker)),
            _dir_lock: Some(dir_lock),
        })
    }

    /// Toggles automatic mid-stream compaction (useful for bulk shard ingestion that compacts once at end).
    pub fn set_auto_compact(&self, enabled: bool) {
        self.auto_compact.store(enabled, Ordering::Relaxed);
    }

    fn spawn_wal_worker(
        wal_path: PathBuf,
        metrics: Arc<PersistenceMetrics>,
    ) -> Result<WalWorkerHandle, FabricError> {
        let (tx, rx) = mpsc::sync_channel::<WalWorkerMsg>(DEFAULT_WAL_QUEUE_CAP);
        let join = std::thread::Builder::new()
            .name("d1-wal-worker".to_string())
            .spawn(move || {
                while let Ok(msg) = rx.recv() {
                    let _ = metrics.queue_depth.fetch_update(
                        Ordering::Relaxed,
                        Ordering::Relaxed,
                        |v| Some(v.saturating_sub(1)),
                    );
                    match msg {
                        WalWorkerMsg::Append { entry, reply } => {
                            let res = Self::write_wal_record(&wal_path, &entry, &metrics);
                            if res.is_err() {
                                metrics.worker_errors.fetch_add(1, Ordering::Relaxed);
                            }
                            let _ = reply.send(res);
                        }
                        WalWorkerMsg::Barrier { reply } => {
                            let _ = reply.send(());
                        }
                        WalWorkerMsg::Shutdown => break,
                    }
                }
            })
            .map_err(|e| FabricError::Internal(format!("failed to spawn WAL worker: {e}")))?;

        Ok(WalWorkerHandle {
            tx,
            join: Mutex::new(Some(join)),
        })
    }

    fn write_wal_record(
        wal_path: &Path,
        entry: &LedgerWalEntry,
        metrics: &PersistenceMetrics,
    ) -> Result<(), FabricError> {
        let mut line = serde_json::to_vec(entry)
            .map_err(|e| FabricError::Internal(format!("failed to serialize WAL entry: {e}")))?;
        line.push(b'\n');

        let t0 = Instant::now();
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(wal_path)
            .map_err(|e| FabricError::Internal(format!("failed to open WAL: {e}")))?;
        file.write_all(&line)
            .map_err(|e| FabricError::Internal(format!("failed to write WAL: {e}")))?;
        let t1 = Instant::now();
        file.sync_data()
            .map_err(|e| FabricError::Internal(format!("failed to fsync WAL: {e}")))?;
        let t2 = Instant::now();

        metrics
            .wal_append_us_total
            .fetch_add(t1.duration_since(t0).as_micros() as u64, Ordering::Relaxed);
        metrics
            .wal_sync_us_total
            .fetch_add(t2.duration_since(t1).as_micros() as u64, Ordering::Relaxed);
        metrics.wal_records.fetch_add(1, Ordering::Relaxed);
        metrics
            .wal_bytes
            .fetch_add(line.len() as u64, Ordering::Relaxed);
        Ok(())
    }

    /// Streams the live `LedgerState` snapshot directly to disk with ZERO cloning of `media_assets`
    /// and ZERO multi-GB `Vec<u8>` allocations, using crash-safe WAL segment sealing and atomic
    /// hard-link `.bak` rotation. Caller MUST hold `self.tx_lock`.
    fn compact_locked(&self) -> Result<(), FabricError> {
        let (Some(ref dir), Some(ref worker)) = (&self.root_dir, &self.wal_worker) else {
            return Ok(());
        };

        if self
            .metrics
            .compaction_in_progress
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Ok(());
        }

        struct CompactionReset<'a>(&'a AtomicBool);
        impl Drop for CompactionReset<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let _reset = CompactionReset(&self.metrics.compaction_in_progress);
        let t0 = Instant::now();

        // Preflight free disk space so compaction never exhausts the volume mid-write.
        let min_free = configured_min_free_disk_bytes();
        if min_free > 0 {
            if let Some(avail) = disk_free_bytes(dir) {
                if avail < min_free {
                    return Err(FabricError::Internal(format!(
                        "insufficient free disk space for compaction: {} MiB available, {} MiB required",
                        avail / (1024 * 1024),
                        min_free / (1024 * 1024)
                    )));
                }
            }
        }

        // 1. Drain WAL worker so every committed WAL entry up to `last_applied_seq` is flushed.
        let (barrier_tx, barrier_rx) = mpsc::sync_channel(1);
        worker
            .tx
            .send(WalWorkerMsg::Barrier { reply: barrier_tx })
            .map_err(|_| FabricError::Internal("WAL worker unavailable".to_string()))?;
        barrier_rx
            .recv_timeout(Duration::from_secs(30))
            .map_err(|_| FabricError::Internal("WAL barrier timed out".to_string()))?;

        let snapshot_path = dir.join("ledger.snapshot.json");
        let snapshot_bak_path = dir.join("ledger.snapshot.json.bak");
        let wal_path = dir.join("ledger.wal.jsonl");
        let sealed_wal_path = dir.join("ledger.wal.sealed.jsonl");

        // 2. Seal active WAL segment so any crash before snapshot completion preserves every record.
        if wal_path.exists() && fs::metadata(&wal_path).map(|m| m.len()).unwrap_or(0) > 0 {
            if sealed_wal_path.exists() {
                // Append active WAL onto existing sealed WAL (from an earlier interrupted compaction).
                let mut dst = OpenOptions::new()
                    .append(true)
                    .open(&sealed_wal_path)
                    .map_err(|e| {
                        FabricError::Internal(format!("failed to open sealed WAL for merge: {e}"))
                    })?;
                let mut src = File::open(&wal_path).map_err(|e| {
                    FabricError::Internal(format!("failed to open WAL for merge: {e}"))
                })?;
                std::io::copy(&mut src, &mut dst).map_err(|e| {
                    FabricError::Internal(format!("failed to merge WAL into sealed segment: {e}"))
                })?;
                dst.sync_all().map_err(|e| {
                    FabricError::Internal(format!("failed to fsync sealed WAL: {e}"))
                })?;
                let trunc = OpenOptions::new()
                    .write(true)
                    .open(&wal_path)
                    .map_err(|e| {
                        FabricError::Internal(format!("failed to open WAL for reset: {e}"))
                    })?;
                trunc
                    .set_len(0)
                    .and_then(|_| trunc.sync_all())
                    .map_err(|e| {
                        FabricError::Internal(format!("failed to reset merged WAL: {e}"))
                    })?;
            } else {
                fs::rename(&wal_path, &sealed_wal_path)
                    .map_err(|e| FabricError::Internal(format!("failed to seal WAL: {e}")))?;
                fsync_dir(dir);
            }
        }

        // 3. Prune expired transient maps in-place (microseconds; media_assets untouched & uncloned).
        {
            let mut guard = self.state.write();
            let now = chrono::Utc::now();
            guard.sessions.retain(|_, s| s.expires_at > now);
            guard
                .carts
                .retain(|_, c| !c.items.is_empty() || c.promo_code.is_some());
            if guard.committed_tx_outcomes.len() > 20_000 {
                let excess = guard.committed_tx_outcomes.len() - 20_000;
                let keys: Vec<String> = guard
                    .committed_tx_outcomes
                    .keys()
                    .take(excess)
                    .cloned()
                    .collect();
                for k in keys {
                    guard.committed_tx_outcomes.remove(&k);
                }
            }
            guard.compacted_seq = guard.last_applied_seq;
        }

        // 4. Stream SnapshotView<'a> directly to temp file under shared read lock (readers stay unblocked!).
        let tmp_path = dir.join(format!(
            ".ledger.snapshot.json.tmp.{}.{}",
            std::process::id(),
            Uuid::new_v4()
        ));
        let mut tmp_guard = TempFileGuard::new(tmp_path.clone());

        {
            let guard = self.state.read();
            let compress = should_compress_snapshot(&guard);
            let view = SnapshotView::from(&*guard);

            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp_path)
                .map_err(|e| {
                    FabricError::Internal(format!("failed to create snapshot temp file: {e}"))
                })?;
            let buf_writer = BufWriter::with_capacity(STREAM_BUF_BYTES, file);

            let inner_file = if compress {
                let mut gz = GzEncoder::new(buf_writer, Compression::fast());
                serde_json::to_writer(&mut gz, &view).map_err(|e| {
                    FabricError::Internal(format!("failed to stream gzip snapshot: {e}"))
                })?;
                let mut bw = gz.finish().map_err(|e| {
                    FabricError::Internal(format!("failed to finish gzip snapshot: {e}"))
                })?;
                bw.flush().map_err(|e| {
                    FabricError::Internal(format!("failed to flush gzip snapshot: {e}"))
                })?;
                bw.into_inner().map_err(|e| {
                    FabricError::Internal(format!("failed to extract gzip snapshot file: {e}"))
                })?
            } else {
                let mut bw = buf_writer;
                serde_json::to_writer(&mut bw, &view).map_err(|e| {
                    FabricError::Internal(format!("failed to stream snapshot JSON: {e}"))
                })?;
                bw.flush().map_err(|e| {
                    FabricError::Internal(format!("failed to flush snapshot JSON: {e}"))
                })?;
                bw.into_inner().map_err(|e| {
                    FabricError::Internal(format!("failed to extract snapshot file: {e}"))
                })?
            };

            inner_file.sync_all().map_err(|e| {
                FabricError::Internal(format!("failed to fsync snapshot file: {e}"))
            })?;
        }

        // 5. Atomically rotate previous snapshot -> .bak (O(1) hard-link + rename), then promote new snapshot.
        atomic_backup_existing(&snapshot_path, &snapshot_bak_path)?;
        fs::rename(&tmp_path, &snapshot_path)
            .map_err(|e| FabricError::Internal(format!("failed to rename snapshot: {e}")))?;
        tmp_guard.disarm();
        fsync_dir(dir);

        // 6. Snapshot is now durable on disk; safely remove sealed WAL segment.
        if sealed_wal_path.exists() {
            fs::remove_file(&sealed_wal_path).map_err(|e| {
                FabricError::Internal(format!("failed to remove sealed WAL after compact: {e}"))
            })?;
            fsync_dir(dir);
        }

        self.metrics.wal_records.store(0, Ordering::Relaxed);
        self.metrics.wal_bytes.store(0, Ordering::Relaxed);
        self.metrics.compactions.fetch_add(1, Ordering::Relaxed);
        self.metrics
            .compaction_us_total
            .fetch_add(t0.elapsed().as_micros() as u64, Ordering::Relaxed);
        Ok(())
    }

    /// Executes a validated, durable ledger transaction:
    /// 1. Acquires `tx_lock` for serialized write validation.
    /// 2. Runs `plan(&LedgerState)` under `state.read()` to validate and build `(LedgerWalEntry, T)`.
    /// 3. Commits `LedgerWalEntry` durably to the WAL worker (append + fsync).
    /// 4. Applies the entry to `state.write()` and runs zero-clone compaction when threshold is reached.
    pub fn commit<F, T>(&self, plan: F) -> Result<T, FabricError>
    where
        F: FnOnce(&LedgerState, u64) -> Result<(LedgerWalEntry, T), FabricError>,
    {
        let start = Instant::now();
        let _tx_guard = self
            .tx_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        let seq = self.next_seq.fetch_add(1, Ordering::SeqCst);
        let (entry, output) = {
            let guard = self.state.read();
            plan(&guard, seq)?
        };

        if let Some(ref worker) = self.wal_worker {
            let (reply_tx, reply_rx) = mpsc::sync_channel(1);
            let msg = WalWorkerMsg::Append {
                entry: Box::new(entry.clone()),
                reply: reply_tx,
            };
            match worker.tx.try_send(msg) {
                Ok(()) => {}
                Err(TrySendError::Full(msg)) => {
                    self.metrics
                        .rejected_queue_full
                        .fetch_add(1, Ordering::Relaxed);
                    let _ = msg;
                    return Err(FabricError::Conflict(
                        "WAL commit queue full; retry shortly".to_string(),
                    ));
                }
                Err(TrySendError::Disconnected(_)) => {
                    return Err(FabricError::Internal("WAL worker disconnected".to_string()));
                }
            }
            self.metrics.queue_depth.fetch_add(1, Ordering::Relaxed);
            reply_rx
                .recv_timeout(Duration::from_millis(DEFAULT_WAL_QUEUE_TIMEOUT_MS))
                .map_err(|_| {
                    self.metrics
                        .rejected_timeout
                        .fetch_add(1, Ordering::Relaxed);
                    FabricError::Internal("WAL commit timed out".to_string())
                })??;
        }

        let should_compact = {
            let mut guard = self.state.write();
            entry.apply(&mut guard);
            self.wal_worker.is_some()
                && self.auto_compact.load(Ordering::Relaxed)
                && !self.metrics.compaction_in_progress.load(Ordering::Acquire)
                && self.metrics.wal_records.load(Ordering::Relaxed)
                    >= configured_compaction_threshold() as u64
        };

        // Run zero-clone streaming compaction while tx_lock ensures strict WAL segment ordering
        // (readers remain completely unblocked during streaming via state.read()).
        if should_compact && self.compact_locked().is_err() {
            self.metrics.worker_errors.fetch_add(1, Ordering::Relaxed);
        }

        drop(_tx_guard);

        self.metrics.authoritative_seq.store(seq, Ordering::Relaxed);
        let elapsed_us = start.elapsed().as_micros() as u64;
        self.metrics
            .last_commit_latency_us
            .store(elapsed_us, Ordering::Relaxed);
        self.metrics
            .commit_latency_us_total
            .fetch_add(elapsed_us, Ordering::Relaxed);
        let prev_ewma = self.metrics.ewma_commit_us.load(Ordering::Relaxed);
        let new_ewma = if prev_ewma == 0 {
            elapsed_us
        } else {
            (prev_ewma * 7 + elapsed_us) / 8
        };
        self.metrics
            .ewma_commit_us
            .store(new_ewma, Ordering::Relaxed);

        Ok(output)
    }

    pub fn read_state<F, T>(&self, f: F) -> T
    where
        F: FnOnce(&LedgerState) -> T,
    {
        let guard = self.state.read();
        f(&guard)
    }

    pub fn force_compact(&self) -> Result<(), FabricError> {
        if self.wal_worker.is_none() {
            return Ok(());
        }
        let _tx_guard = self
            .tx_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.compact_locked()
    }

    pub fn persistence_stats(&self) -> PersistenceStats {
        let mode = if self.root_dir.is_some() {
            "wal_and_streaming_snapshot_fsync"
        } else {
            "in_memory"
        };
        self.metrics.snapshot(mode)
    }

    pub fn root_dir(&self) -> Option<&Path> {
        self.root_dir.as_deref()
    }
}

pub fn generate_order_number() -> String {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs();
    let suffix = &Uuid::new_v4().simple().to_string()[..6].to_ascii_uppercase();
    format!("ORD-{}-{}", ts % 100_000, suffix)
}
