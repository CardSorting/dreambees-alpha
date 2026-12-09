// [LAYER: CORE]
//! Core `GalxLookupKernel` struct, query execution, asset CRUD, index rebuild, and corpus stats.

use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::Utc;

use crate::core::capability_adapter::AlphaCapabilityAdapter;
use crate::domain::{
    build_derived_index, canonicalize_concepts, normalize_prompt, parse_mage_url,
    score_query_against_asset, seed_media_asset_record, CorpusStats, ExtractionStatus, FabricError,
    IAlphaCapabilityAdapter, LookupMatch, LookupResponse, MageAssetTrace, MediaAssetRecord,
};
use crate::ledger::{D1Ledger, LedgerWalEntry, PersistenceStats};
use crate::storage::R2ObjectStore;

#[derive(Clone)]
pub struct GalxLookupKernel {
    pub(crate) ledger: D1Ledger,
    pub(crate) r2: R2ObjectStore,
    pub(crate) capability: Arc<AlphaCapabilityAdapter>,
}

impl GalxLookupKernel {
    pub fn new(ledger: D1Ledger, r2: R2ObjectStore) -> Self {
        Self::new_with_capability(ledger, r2, Arc::new(AlphaCapabilityAdapter::new()))
    }

    pub fn new_with_capability(
        ledger: D1Ledger,
        r2: R2ObjectStore,
        capability: Arc<AlphaCapabilityAdapter>,
    ) -> Self {
        Self {
            ledger,
            r2,
            capability,
        }
    }

    pub fn capability(&self) -> &Arc<AlphaCapabilityAdapter> {
        &self.capability
    }

    pub fn set_auto_compact(&self, enabled: bool) {
        self.ledger.set_auto_compact(enabled);
    }

    pub fn persistence_stats(&self) -> PersistenceStats {
        self.ledger.persistence_stats()
    }

    /// Seeds the canonical `lookup.md` seed asset if the media inventory is empty.
    pub fn seed_default_asset_if_empty(&self) -> Result<bool, FabricError> {
        let is_empty = self.ledger.read_state(|s| s.media_assets.is_empty());
        if !is_empty {
            return Ok(false);
        }
        let seed = seed_media_asset_record(Utc::now());
        self.ledger
            .commit(|_, seq| Ok((LedgerWalEntry::UpsertMediaAsset { seq, asset: seed }, ())))?;
        self.capability.bump_lookup_epoch();
        Ok(true)
    }

    /// Parses and validates a Mage.space CDN URL into its identity trace.
    pub fn resolve_mage_url(&self, url: &str) -> Result<MageAssetTrace, FabricError> {
        parse_mage_url(url)
    }

    /// Executes the GALX pseudo-inference lookup flow:
    /// `User prompt -> normalization -> concept expansion -> similarity scoring -> ranked assets`.
    pub fn lookup(&self, query: &str, limit: usize) -> Result<LookupResponse, FabricError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Err(FabricError::BadRequest(
                "lookup query prompt must not be empty".to_string(),
            ));
        }
        let max_results = limit.clamp(1, 100);
        let normalized_tokens = normalize_prompt(trimmed);
        let expanded_concepts = canonicalize_concepts(&normalized_tokens);

        let (total_indexed, mut matches): (usize, Vec<LookupMatch>) =
            self.ledger.read_state(|state| {
                let mut indexed_count = 0usize;
                let mut hits = Vec::new();
                for asset in state.media_assets.values() {
                    if !matches!(asset.status, ExtractionStatus::Failed { .. }) {
                        indexed_count += 1;
                    }
                    if let Some(m) = score_query_against_asset(trimmed, asset) {
                        hits.push(m);
                    }
                }
                (indexed_count, hits)
            });

        matches.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.image_id.cmp(&b.image_id))
        });
        matches.truncate(max_results);

        Ok(LookupResponse {
            query: trimmed.to_string(),
            normalized_tokens,
            expanded_concepts,
            total_indexed,
            matches,
        })
    }

    /// Retrieves a single media asset record by its stable `image_id`.
    pub fn get_asset(&self, image_id: &str) -> Result<MediaAssetRecord, FabricError> {
        self.ledger
            .read_state(|s| s.media_assets.get(image_id).cloned())
            .ok_or_else(|| FabricError::NotFound(format!("media asset '{image_id}' not found")))
    }

    /// Lists media assets in the inventory, optionally filtered by status.
    pub fn list_assets(&self, status_filter: Option<&str>) -> Vec<MediaAssetRecord> {
        let mut items: Vec<MediaAssetRecord> = self.ledger.read_state(|s| {
            s.media_assets
                .values()
                .filter(|a| match status_filter {
                    Some("failed") => matches!(a.status, ExtractionStatus::Failed { .. }),
                    Some("indexed") => matches!(a.status, ExtractionStatus::Indexed),
                    Some("pending") => matches!(a.status, ExtractionStatus::Pending),
                    Some("recovered") => matches!(a.status, ExtractionStatus::Recovered),
                    Some("annotated") => matches!(a.status, ExtractionStatus::Annotated),
                    _ => true,
                })
                .cloned()
                .collect()
        });
        items.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.image_id.cmp(&b.image_id))
        });
        items
    }

    /// Removes a media asset record from the inventory.
    pub fn delete_asset(&self, image_id: &str) -> Result<(), FabricError> {
        self.ledger.commit(|state, seq| {
            if !state.media_assets.contains_key(image_id) {
                return Err(FabricError::NotFound(format!(
                    "media asset '{image_id}' not found"
                )));
            }
            Ok((
                LedgerWalEntry::DeleteMediaAsset {
                    seq,
                    image_id: image_id.to_string(),
                },
                (),
            ))
        })?;
        self.capability.bump_lookup_epoch();
        Ok(())
    }

    /// Regenerates derived similarity indexes for all non-failed assets in batches
    /// without altering original provenance, source references, or file metadata.
    pub fn rebuild_index(&self) -> Result<usize, FabricError> {
        let assets: Vec<MediaAssetRecord> = self
            .ledger
            .read_state(|s| s.media_assets.values().cloned().collect());

        let now = Utc::now();
        let mut updated = Vec::new();
        for mut asset in assets {
            if matches!(asset.status, ExtractionStatus::Failed { .. }) {
                continue;
            }
            asset.derived_index = build_derived_index(&asset);
            asset.provenance.indexed_at = Some(now);
            asset.status = ExtractionStatus::Indexed;
            asset.updated_at = now;
            updated.push(asset);
        }

        let rebuilt = updated.len();
        for chunk in updated.chunks(1000) {
            let batch = chunk.to_vec();
            self.ledger.commit(|_, seq| {
                Ok((
                    LedgerWalEntry::UpsertMediaAssetBatch { seq, assets: batch },
                    (),
                ))
            })?;
        }
        self.capability.bump_lookup_epoch();
        Ok(rebuilt)
    }

    /// Returns observable corpus inventory and metadata coverage statistics.
    pub fn corpus_stats(&self) -> CorpusStats {
        self.ledger.read_state(|state| {
            let mut stats = CorpusStats {
                total_assets: state.media_assets.len(),
                ..Default::default()
            };
            let mut creation_ids = BTreeSet::new();
            for asset in state.media_assets.values() {
                creation_ids.insert(asset.creation_id.clone());
                stats.total_source_references += asset.source_references.len();
                if asset.original_prompt.is_some() {
                    stats.assets_with_original_prompt += 1;
                }
                if asset.file_metadata.content_hash.is_some() {
                    stats.assets_with_content_hash += 1;
                }
                match asset.status {
                    ExtractionStatus::Indexed => stats.indexed_count += 1,
                    ExtractionStatus::Failed { .. } => stats.failed_count += 1,
                    ExtractionStatus::Pending => stats.pending_count += 1,
                    ExtractionStatus::Recovered => stats.recovered_count += 1,
                    ExtractionStatus::Annotated => stats.annotated_count += 1,
                }
            }
            stats.unique_creation_ids = creation_ids.len();
            stats
        })
    }
}
