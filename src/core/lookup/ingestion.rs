// [LAYER: CORE]
//! Asset ingestion, deduplication, directory scanning, and R2 raw-byte caching.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use chrono::{DateTime, Utc};

use crate::core::lookup::kernel::GalxLookupKernel;
use crate::domain::{
    build_derived_index, discover_mage_urls_in_text, parse_mage_url, AnnotationProvenance,
    BatchIngestItemResult, BatchIngestReport, DerivedRetrievalIndex, ExtractionStatus, FabricError,
    IAlphaCapabilityAdapter, MediaAssetRecord, SourceReference, UpsertMediaAssetRequest,
    LOOKUP_SCHEMA_VERSION,
};
use crate::ledger::{LedgerState, LedgerWalEntry};
use crate::plumbing::crypto::sha256_hex;

fn merge_unique_strings(existing: Option<&Vec<String>>, incoming: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    if let Some(prev) = existing {
        for item in prev {
            let trimmed = item.trim();
            if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
                out.push(trimmed.to_string());
            }
        }
    }
    for item in incoming {
        let trimmed = item.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
            out.push(trimmed.to_string());
        }
    }
    out
}

fn prepare_media_record(
    state: &LedgerState,
    in_batch_assets: &std::collections::HashMap<String, MediaAssetRecord>,
    in_batch_hashes: &std::collections::HashMap<String, String>,
    req: UpsertMediaAssetRequest,
    now: DateTime<Utc>,
) -> Result<(MediaAssetRecord, bool), FabricError> {
    let trace = parse_mage_url(&req.original_url)?;
    if req.failure_reason.is_none() && req.canonical_description.trim().is_empty() {
        return Err(FabricError::BadRequest(
            "canonical_description is required unless failure_reason is provided".to_string(),
        ));
    }

    let source_project = req
        .source_project
        .unwrap_or_else(|| "dreambees-corpus".to_string());
    let source_record_id = req
        .source_record_id
        .unwrap_or_else(|| trace.image_id.clone());

    let existing_id = if in_batch_assets.contains_key(&trace.image_id)
        || state.media_assets.contains_key(&trace.image_id)
    {
        Some(trace.image_id.clone())
    } else if let Some(ref fm) = req.file_metadata {
        fm.content_hash.as_ref().and_then(|h| {
            in_batch_hashes
                .get(h)
                .cloned()
                .or_else(|| state.media_content_hash_index.get(h).cloned())
        })
    } else {
        None
    };

    let existing = existing_id.as_ref().and_then(|id| {
        in_batch_assets
            .get(id)
            .or_else(|| state.media_assets.get(id))
    });
    let was_existing = existing.is_some();

    let mut source_references = existing
        .map(|e| e.source_references.clone())
        .unwrap_or_default();

    let already_linked = source_references
        .iter()
        .any(|sr| sr.source_project == source_project && sr.record_id == source_record_id);
    if !already_linked {
        source_references.push(SourceReference {
            source_project: source_project.clone(),
            record_id: source_record_id,
            original_url: trace.original_url.clone(),
            discovered_at: now,
        });
    }

    let mut file_metadata = req
        .file_metadata
        .clone()
        .or_else(|| existing.map(|e| e.file_metadata.clone()))
        .unwrap_or_default();
    if file_metadata.file_format.trim().is_empty() {
        file_metadata.file_format = trace.file_format.clone();
    }

    let original_prompt = req
        .original_prompt
        .clone()
        .or_else(|| existing.and_then(|e| e.original_prompt.clone()));

    let status = if let Some(ref reason) = req.failure_reason {
        ExtractionStatus::Failed {
            reason: reason.clone(),
        }
    } else {
        ExtractionStatus::Indexed
    };

    let target_image_id = existing
        .map(|e| e.image_id.clone())
        .unwrap_or_else(|| trace.image_id.clone());
    let target_creation_id = existing
        .map(|e| e.creation_id.clone())
        .unwrap_or_else(|| trace.creation_id.clone());
    let target_url = existing
        .map(|e| e.original_url.clone())
        .unwrap_or_else(|| trace.original_url.clone());
    let target_path = existing
        .map(|e| e.object_path.clone())
        .unwrap_or_else(|| trace.object_path.clone());

    let extracted_at = existing.map(|e| e.provenance.extracted_at).unwrap_or(now);

    let mut record = MediaAssetRecord {
        image_id: target_image_id,
        creation_id: target_creation_id,
        original_url: target_url,
        object_path: target_path,
        source_references,
        file_metadata,
        original_prompt,
        canonical_description: req.canonical_description.trim().to_string(),
        visual_attributes: req.visual_attributes.clone(),
        prompt_aliases: merge_unique_strings(
            existing.map(|e| &e.prompt_aliases),
            &req.prompt_aliases,
        ),
        retrieval_tags: merge_unique_strings(
            existing.map(|e| &e.retrieval_tags),
            &req.retrieval_tags,
        ),
        derived_index: DerivedRetrievalIndex::default(),
        provenance: AnnotationProvenance {
            schema_version: LOOKUP_SCHEMA_VERSION,
            extraction_source: req
                .extraction_source
                .clone()
                .unwrap_or_else(|| source_project.clone()),
            annotation_method: req
                .annotation_method
                .clone()
                .unwrap_or_else(|| "galx_manual_or_pipeline_v1".to_string()),
            extracted_at,
            annotated_at: Some(now),
            indexed_at: if matches!(status, ExtractionStatus::Indexed) {
                Some(now)
            } else {
                None
            },
        },
        status,
        updated_at: now,
    };

    if !matches!(record.status, ExtractionStatus::Failed { .. }) {
        record.derived_index = build_derived_index(&record);
    }

    Ok((record, was_existing))
}

impl GalxLookupKernel {
    /// Resumable, idempotent asset ingestion with content-hash deduplication
    /// that preserves all source project/record relationships.
    pub fn ingest_asset(
        &self,
        req: UpsertMediaAssetRequest,
    ) -> Result<MediaAssetRecord, FabricError> {
        let now = Utc::now();
        let empty_assets = std::collections::HashMap::new();
        let empty_hashes = std::collections::HashMap::new();
        let res = self.ledger.commit(|state, seq| {
            let (record, _) =
                prepare_media_record(state, &empty_assets, &empty_hashes, req.clone(), now)?;
            let out = record.clone();
            Ok((LedgerWalEntry::UpsertMediaAsset { seq, asset: record }, out))
        })?;
        self.capability.bump_lookup_epoch();
        Ok(res)
    }

    /// Resumable, per-item fault-tolerant batch ingestion committed in a single WAL batch entry
    /// to prevent lock contention and mid-batch compaction storms.
    pub fn ingest_batch(&self, items: Vec<UpsertMediaAssetRequest>) -> BatchIngestReport {
        let now = Utc::now();
        let total_submitted = items.len();
        let commit_res = self.ledger.commit(|state, seq| {
            let mut report = BatchIngestReport {
                total_submitted,
                ..Default::default()
            };
            let mut in_batch_assets: std::collections::HashMap<String, MediaAssetRecord> =
                std::collections::HashMap::new();
            let mut in_batch_hashes: std::collections::HashMap<String, String> =
                std::collections::HashMap::new();

            for item in &items {
                let original_url = item.original_url.clone();
                match prepare_media_record(
                    state,
                    &in_batch_assets,
                    &in_batch_hashes,
                    item.clone(),
                    now,
                ) {
                    Ok((record, was_existing)) => {
                        let is_failed = matches!(record.status, ExtractionStatus::Failed { .. });
                        if is_failed {
                            report.failed_count += 1;
                        } else {
                            report.ingested_count += 1;
                            if was_existing {
                                report.deduplicated_count += 1;
                            }
                        }
                        let err = match &record.status {
                            ExtractionStatus::Failed { reason } => Some(reason.clone()),
                            _ => None,
                        };
                        report.results.push(BatchIngestItemResult {
                            original_url,
                            image_id: Some(record.image_id.clone()),
                            outcome: if is_failed {
                                "failed".to_string()
                            } else if was_existing {
                                "deduplicated".to_string()
                            } else {
                                "ingested".to_string()
                            },
                            deduplicated: was_existing && !is_failed,
                            error: err,
                        });
                        if let Some(ref h) = record.file_metadata.content_hash {
                            in_batch_hashes.insert(h.clone(), record.image_id.clone());
                        }
                        in_batch_assets.insert(record.image_id.clone(), record);
                    }
                    Err(e) => {
                        report.failed_count += 1;
                        report.results.push(BatchIngestItemResult {
                            original_url,
                            image_id: None,
                            outcome: "error".to_string(),
                            deduplicated: false,
                            error: Some(e.to_string()),
                        });
                    }
                }
            }

            let assets: Vec<MediaAssetRecord> = in_batch_assets.into_values().collect();
            Ok((
                LedgerWalEntry::UpsertMediaAssetBatch { seq, assets },
                report,
            ))
        });

        match commit_res {
            Ok(report) => {
                self.capability.bump_lookup_epoch();
                report
            }
            Err(e) => BatchIngestReport {
                total_submitted,
                failed_count: total_submitted,
                results: items
                    .into_iter()
                    .map(|it| BatchIngestItemResult {
                        original_url: it.original_url,
                        image_id: None,
                        outcome: "error".to_string(),
                        deduplicated: false,
                        error: Some(e.to_string()),
                    })
                    .collect(),
                ..Default::default()
            },
        }
    }

    /// Parses a JSON manifest (either `[...]` or `{"assets": [...]}`) and runs `ingest_batch`.
    pub fn ingest_from_manifest_json(
        &self,
        json_str: &str,
    ) -> Result<BatchIngestReport, FabricError> {
        #[derive(serde::Deserialize)]
        struct ManifestWrapper {
            assets: Vec<UpsertMediaAssetRequest>,
        }

        let items: Vec<UpsertMediaAssetRequest> =
            if let Ok(arr) = serde_json::from_str::<Vec<UpsertMediaAssetRequest>>(json_str) {
                arr
            } else {
                let wrapper: ManifestWrapper = serde_json::from_str(json_str).map_err(|e| {
                    FabricError::BadRequest(format!("invalid lookup manifest JSON: {e}"))
                })?;
                wrapper.assets
            };

        Ok(self.ingest_batch(items))
    }

    /// Recursively scans a directory for Mage.space CDN URLs in text/export files.
    pub fn scan_directory_for_mage_traces(
        &self,
        root: &Path,
    ) -> Result<Vec<SourceReference>, FabricError> {
        if !root.exists() {
            return Err(FabricError::NotFound(format!(
                "scan root '{}' does not exist",
                root.display()
            )));
        }
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        Self::scan_dir_recursive(root, root, &mut seen, &mut out)?;
        Ok(out)
    }

    fn scan_dir_recursive(
        base: &Path,
        current: &Path,
        seen: &mut BTreeSet<(String, String)>,
        out: &mut Vec<SourceReference>,
    ) -> Result<(), FabricError> {
        if current.is_file() {
            Self::scan_single_file(base, current, seen, out);
            return Ok(());
        }
        let entries = fs::read_dir(current)
            .map_err(|e| FabricError::Internal(format!("failed to read directory: {e}")))?;
        for entry in entries {
            let entry = entry
                .map_err(|e| FabricError::Internal(format!("failed to read dir entry: {e}")))?;
            let path = entry.path();
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if matches!(
                    name,
                    ".git" | "target" | "node_modules" | "dist" | ".dreambees-local"
                ) {
                    continue;
                }
            }
            if path.is_dir() {
                Self::scan_dir_recursive(base, &path, seen, out)?;
            } else if path.is_file() {
                Self::scan_single_file(base, &path, seen, out);
            }
        }
        Ok(())
    }

    fn scan_single_file(
        base: &Path,
        file: &Path,
        seen: &mut BTreeSet<(String, String)>,
        out: &mut Vec<SourceReference>,
    ) {
        let ext = file
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(
            ext.as_str(),
            "md" | "json" | "txt" | "csv" | "toml" | "yaml" | "yml" | "ts" | "tsx" | "rs"
        ) {
            return;
        }
        let Ok(content) = fs::read_to_string(file) else {
            return;
        };
        let rel = file
            .strip_prefix(base)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        let now = Utc::now();
        for trace in discover_mage_urls_in_text(&content) {
            if seen.insert((rel.clone(), trace.image_id.clone())) {
                out.push(SourceReference {
                    source_project: "workspace-scan".to_string(),
                    record_id: format!("{rel}#{}", trace.image_id),
                    original_url: trace.original_url,
                    discovered_at: now,
                });
            }
        }
    }

    /// Caches raw media bytes in `R2ObjectStore` and updates `content_hash` / `file_size_bytes`.
    pub fn cache_raw_media_bytes(
        &self,
        image_id: &str,
        bytes: &[u8],
    ) -> Result<String, FabricError> {
        let mut asset = self.get_asset(image_id)?;
        let ext = if asset.file_metadata.file_format.trim().is_empty() {
            "bin"
        } else {
            asset.file_metadata.file_format.trim()
        };
        let key = format!("lookup/media/{image_id}.{ext}");
        self.r2.put_bytes(&key, bytes)?;

        let content_hash = sha256_hex(bytes);
        asset.file_metadata.content_hash = Some(content_hash);
        asset.file_metadata.file_size_bytes = Some(bytes.len() as u64);
        asset.updated_at = Utc::now();

        self.ledger
            .commit(|_, seq| Ok((LedgerWalEntry::UpsertMediaAsset { seq, asset }, ())))?;

        Ok(key)
    }

    /// Reads cached raw media bytes from `R2ObjectStore` if present.
    pub fn get_cached_raw_media_bytes(
        &self,
        image_id: &str,
    ) -> Result<Option<Vec<u8>>, FabricError> {
        let asset = self.get_asset(image_id)?;
        let ext = if asset.file_metadata.file_format.trim().is_empty() {
            "bin"
        } else {
            asset.file_metadata.file_format.trim()
        };
        let key = format!("lookup/media/{image_id}.{ext}");
        self.r2.get_bytes(&key)
    }
}
