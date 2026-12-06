// [LAYER: CORE]
//! Sharded JSONB (`GLXB` v2 compressed via HEAV3NS-MICRO codec) R2 + D1 backup & streaming ingest.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;

use crate::core::lookup::kernel::GalxLookupKernel;
use crate::domain::{
    decode_jsonb_shard, encode_compressed_jsonb_shard, shard_index_for_id, BatchIngestReport,
    FabricError, MediaAssetRecord, ShardDescriptor, ShardedBackupManifest, UpsertMediaAssetRequest,
    LOOKUP_SCHEMA_VERSION,
};
use crate::ledger::LedgerWalEntry;
use crate::plumbing::crypto::sha256_hex;

impl GalxLookupKernel {
    /// Forces `D1Ledger` WAL snapshot compaction (including `.bak` fallback)
    /// and returns `(r2_objects, r2_bytes)` for R2 + D1 backup verification.
    pub fn backup_compact(&self) -> Result<(usize, usize), FabricError> {
        self.ledger.force_compact()?;
        Ok((self.r2.object_count(), self.r2.total_bytes()))
    }

    /// Exports all `D1Ledger` media assets into deterministic compressed `GLXB` v2 JSONB shards
    /// inside `R2ObjectStore` (`lookup/shards/shard_XXXX.jsonb` + `lookup/shards/manifest.json`).
    pub fn export_sharded_jsonb_to_r2(
        &self,
        num_shards: usize,
    ) -> Result<ShardedBackupManifest, FabricError> {
        let shard_count = num_shards.clamp(1, 1024);
        let assets: Vec<MediaAssetRecord> = self
            .ledger
            .read_state(|s| s.media_assets.values().cloned().collect());

        let mut buckets: BTreeMap<usize, Vec<MediaAssetRecord>> = BTreeMap::new();
        for asset in assets {
            let sid = shard_index_for_id(&asset.image_id, shard_count);
            buckets.entry(sid).or_default().push(asset);
        }

        let mut shards = Vec::new();
        let mut total_records = 0usize;
        let mut total_bytes = 0usize;
        let mut total_raw_bytes = 0usize;

        for (sid, mut recs) in buckets {
            recs.sort_by(|a, b| a.image_id.cmp(&b.image_id));
            let (encoded, raw_byte_size, compressed) = encode_compressed_jsonb_shard(&recs)?;
            let r2_key = format!("lookup/shards/shard_{sid:04}.jsonb");
            let hash = sha256_hex(&encoded);
            let byte_size = encoded.len();
            self.r2.put_bytes(&r2_key, &encoded)?;

            total_records += recs.len();
            total_bytes += byte_size;
            total_raw_bytes += raw_byte_size;
            shards.push(ShardDescriptor {
                shard_id: sid,
                r2_key,
                record_count: recs.len(),
                byte_size,
                raw_byte_size,
                compressed,
                sha256: hash,
            });
        }

        let manifest = ShardedBackupManifest {
            schema_version: LOOKUP_SCHEMA_VERSION,
            shard_count,
            total_records,
            total_bytes,
            total_raw_bytes,
            created_at: Utc::now(),
            shards,
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(|e| {
            FabricError::Internal(format!("failed to serialize sharded manifest: {e}"))
        })?;
        self.r2
            .put_bytes("lookup/shards/manifest.json", &manifest_bytes)?;

        // Prune any orphaned shard files from previous exports with a different shard count.
        let active_keys: std::collections::BTreeSet<&str> =
            manifest.shards.iter().map(|s| s.r2_key.as_str()).collect();
        for existing_key in self.r2.list_prefix("lookup/shards/shard_") {
            if !active_keys.contains(existing_key.as_str()) {
                let _ = self.r2.delete_key(&existing_key);
            }
        }

        Ok(manifest)
    }

    /// Restores `MediaAssetRecord`s from the sharded JSONB backup in `R2ObjectStore`
    /// into `D1Ledger`, streaming one shard at a time.
    pub fn restore_sharded_jsonb_from_r2(&self) -> Result<usize, FabricError> {
        let manifest_bytes = self
            .r2
            .get_bytes("lookup/shards/manifest.json")?
            .ok_or_else(|| {
                FabricError::NotFound("sharded backup manifest not found in R2".to_string())
            })?;
        let manifest: ShardedBackupManifest = serde_json::from_slice(&manifest_bytes)
            .map_err(|e| FabricError::BadRequest(format!("invalid sharded manifest: {e}")))?;

        let mut restored = 0usize;
        for desc in &manifest.shards {
            let shard_bytes = self.r2.get_bytes(&desc.r2_key)?.ok_or_else(|| {
                FabricError::NotFound(format!("missing R2 shard '{}'", desc.r2_key))
            })?;
            let actual_hash = sha256_hex(&shard_bytes);
            if actual_hash != desc.sha256 {
                return Err(FabricError::Internal(format!(
                    "R2 shard '{}' checksum mismatch: expected {}, got {actual_hash}",
                    desc.r2_key, desc.sha256
                )));
            }
            let records: Vec<MediaAssetRecord> = decode_jsonb_shard(&shard_bytes)?;
            for record in records {
                self.ledger.commit(|_, seq| {
                    Ok((LedgerWalEntry::UpsertMediaAsset { seq, asset: record }, ()))
                })?;
                restored += 1;
            }
        }
        Ok(restored)
    }

    /// Streams and ingests a directory of `*.jsonb` request shards one shard at a time.
    pub fn ingest_sharded_jsonb_dir(&self, dir: &Path) -> Result<BatchIngestReport, FabricError> {
        if !dir.is_dir() {
            return Err(FabricError::NotFound(format!(
                "JSONB shard directory '{}' not found",
                dir.display()
            )));
        }
        let mut shard_paths: Vec<PathBuf> = fs::read_dir(dir)
            .map_err(|e| FabricError::Internal(format!("failed to read shard dir: {e}")))?
            .filter_map(|e| e.ok().map(|entry| entry.path()))
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("jsonb"))
            .collect();
        shard_paths.sort();

        let mut combined = BatchIngestReport::default();
        for path in shard_paths {
            let bytes = fs::read(&path).map_err(|e| {
                FabricError::Internal(format!("failed to read shard '{}': {e}", path.display()))
            })?;
            let items: Vec<UpsertMediaAssetRequest> = decode_jsonb_shard(&bytes)?;
            let part = self.ingest_batch(items);
            combined.total_submitted += part.total_submitted;
            combined.ingested_count += part.ingested_count;
            combined.deduplicated_count += part.deduplicated_count;
            combined.failed_count += part.failed_count;
            combined.results.extend(part.results);
        }
        Ok(combined)
    }
}
