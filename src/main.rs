// [LAYER: UI]
//! Dreambees Omega server and GALX lookup CLI entrypoint.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use dreambees_omega::core::PseudoInferenceRequest;
use dreambees_omega::domain::lookup::parse_mage_url;
use dreambees_omega::domain::{EvalCase, ShardedBackupManifest, UpsertMediaAssetRequest};
use dreambees_omega::infrastructure::PressBridge;
use dreambees_omega::ledger::D1Ledger;
use dreambees_omega::plumbing::crypto::sha256_hex;
use dreambees_omega::storage::R2ObjectStore;
use dreambees_omega::{
    api::build_router, build_direct_shard_engine, build_lookup_kernel, build_store_service,
    core::StoreService,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct CrawlManifestItem {
    original_url: String,
    source_profile: Option<String>,
    item_url: Option<String>,
    visible_prompt: Option<String>,
    visible_title: Option<String>,
}

fn fetch_url_bytes(url: &str) -> Result<Vec<u8>, String> {
    let output = Command::new("curl")
        .args(["-fsSL", "--max-time", "20", url])
        .output()
        .map_err(|e| format!("failed to spawn curl: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "curl failed ({}): {}",
            output.status,
            stderr.trim()
        ));
    }
    Ok(output.stdout)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let mut host = std::env::var("DREAMBEES_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let mut port: u16 = std::env::var("DREAMBEES_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8787);
    let mut data_dir: Option<PathBuf> = std::env::var("DREAMBEES_DATA_DIR")
        .ok()
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(".dreambees-local")));

    let mut subcommand: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut limit: usize = 10;
    let mut eval_k: usize = 5;
    let mut no_compact = false;
    let mut do_compact = false;
    let mut verify_shards = false;
    let mut shard_only = std::env::var("DREAMBEES_SHARD_ONLY")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let mut max_shards: Option<usize> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "serve"
            | "train-weights"
            | "mood-audit"
            | "style-audit"
            | "micro-infer"
            | "lookup-scan"
            | "lookup-ingest"
            | "lookup-ingest-shards"
            | "lookup-backup-shards"
            | "lookup-restore-shards"
            | "lookup-compact"
            | "lookup-doctor"
            | "lookup-recover"
            | "lookup-query"
            | "lookup-eval"
            | "lookup-stats"
            | "lookup-check" => {
                subcommand = Some(args[i].clone());
            }
            "--host" if i + 1 < args.len() => {
                host = args[i + 1].clone();
                i += 1;
            }
            "--port" if i + 1 < args.len() => {
                port = args[i + 1].parse().unwrap_or(8787);
                i += 1;
            }
            "--data-dir" if i + 1 < args.len() => {
                data_dir = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--in-memory" => {
                data_dir = None;
            }
            "--limit" if i + 1 < args.len() => {
                limit = args[i + 1].parse().unwrap_or(10);
                i += 1;
            }
            "--k" if i + 1 < args.len() => {
                eval_k = args[i + 1].parse().unwrap_or(5);
                i += 1;
            }
            "--no-compact" => {
                no_compact = true;
            }
            "--compact" => {
                do_compact = true;
            }
            "--verify-shards" => {
                verify_shards = true;
            }
            "--shard-only" => {
                shard_only = true;
            }
            "--max-shards" if i + 1 < args.len() => {
                max_shards = args[i + 1].parse().ok();
                i += 1;
            }
            other => {
                positional.push(other.to_string());
            }
        }
        i += 1;
    }

    match subcommand.as_deref() {
        Some("lookup-scan") => {
            let scan_root = positional
                .first()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            let kernel = build_lookup_kernel(data_dir.as_deref())?;
            let refs = kernel.scan_directory_for_mage_traces(&scan_root)?;
            println!("{}", serde_json::to_string_pretty(&refs)?);
            return Ok(());
        }
        Some("lookup-ingest") => {
            let manifest_path = positional
                .first()
                .ok_or("usage: lookup-ingest <manifest.json>")?;
            let raw = fs::read_to_string(manifest_path)?;
            let kernel = build_lookup_kernel(data_dir.as_deref())?;
            let report = kernel.ingest_from_manifest_json(&raw)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            return Ok(());
        }
        Some("lookup-recover") => {
            let manifest_path = positional
                .first()
                .ok_or("usage: lookup-recover <crawl_manifest.json>")?;
            let raw = fs::read_to_string(manifest_path)?;
            let items: Vec<CrawlManifestItem> = serde_json::from_str(&raw)?;
            let kernel = build_lookup_kernel(data_dir.as_deref())?;

            let mut recovered = 0usize;
            let mut failed = 0usize;
            let mut total_bytes = 0usize;

            for item in items {
                let prompt = item
                    .visible_prompt
                    .clone()
                    .or(item.visible_title.clone())
                    .unwrap_or_default();
                let source_project = item
                    .source_profile
                    .clone()
                    .unwrap_or_else(|| "mage.space".to_string());

                match fetch_url_bytes(&item.original_url) {
                    Ok(bytes) => {
                        let byte_len = bytes.len();
                        let record = kernel.ingest_asset(UpsertMediaAssetRequest {
                            original_url: item.original_url.clone(),
                            source_project: Some(source_project),
                            source_record_id: item.item_url.clone(),
                            file_metadata: None,
                            original_prompt: item.visible_prompt.clone(),
                            canonical_description: prompt,
                            visual_attributes: Default::default(),
                            prompt_aliases: vec![],
                            retrieval_tags: vec!["mage.space".to_string()],
                            extraction_source: item.source_profile.clone(),
                            annotation_method: Some("mage_browser_crawl_recover_v1".to_string()),
                            failure_reason: None,
                        })?;
                        kernel.cache_raw_media_bytes(&record.image_id, &bytes)?;
                        recovered += 1;
                        total_bytes += byte_len;
                    }
                    Err(err) => {
                        let _ = kernel.ingest_asset(UpsertMediaAssetRequest {
                            original_url: item.original_url.clone(),
                            source_project: Some(source_project),
                            source_record_id: item.item_url.clone(),
                            file_metadata: None,
                            original_prompt: item.visible_prompt.clone(),
                            canonical_description: String::new(),
                            visual_attributes: Default::default(),
                            prompt_aliases: vec![],
                            retrieval_tags: vec![],
                            extraction_source: item.source_profile.clone(),
                            annotation_method: Some("mage_browser_crawl_recover_v1".to_string()),
                            failure_reason: Some(err),
                        });
                        failed += 1;
                    }
                }
            }

            let (r2_objects, r2_bytes) = kernel.backup_compact()?;
            let stats = kernel.corpus_stats();
            let summary = serde_json::json!({
                "recovered_count": recovered,
                "failed_count": failed,
                "recovered_bytes": total_bytes,
                "r2_backup": { "objects": r2_objects, "bytes": r2_bytes },
                "d1_corpus_stats": stats
            });
            println!("{}", serde_json::to_string_pretty(&summary)?);
            return Ok(());
        }
        Some("lookup-query") => {
            let prompt = positional.join(" ");
            let kernel = build_lookup_kernel(data_dir.as_deref())?;
            let resp = kernel.lookup(&prompt, limit)?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
            return Ok(());
        }
        Some("lookup-eval") => {
            let eval_path = positional
                .first()
                .ok_or("usage: lookup-eval <eval_cases.json> [--k N]")?;
            let raw = fs::read_to_string(eval_path)?;
            let cases: Vec<EvalCase> = serde_json::from_str(&raw)?;
            let kernel = build_lookup_kernel(data_dir.as_deref())?;
            let report = kernel.evaluate_retrieval(&cases, eval_k)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            return Ok(());
        }
        Some("lookup-stats") => {
            let kernel = build_lookup_kernel(data_dir.as_deref())?;
            let stats = kernel.corpus_stats();
            println!("{}", serde_json::to_string_pretty(&stats)?);
            return Ok(());
        }
        Some("lookup-check") => {
            let input = positional
                .first()
                .ok_or("usage: lookup-check <url_or_image_id>")?;
            let (image_id, mut creation_id) = if input.contains("://") {
                let trace = parse_mage_url(input)?;
                (trace.image_id, Some(trace.creation_id))
            } else {
                (input.trim().to_string(), None)
            };
            let kernel = build_lookup_kernel(data_dir.as_deref())?;
            let (in_d1, in_r2_raw, source_count) = match kernel.get_asset(&image_id) {
                Ok(asset) => {
                    creation_id = Some(asset.creation_id);
                    let raw_present =
                        matches!(kernel.get_cached_raw_media_bytes(&image_id), Ok(Some(_)));
                    (true, raw_present, asset.source_references.len())
                }
                Err(_) => (false, false, 0),
            };
            println!(
                "{}",
                serde_json::json!({
                    "backed_up": in_d1,
                    "image_id": image_id,
                    "creation_id": creation_id,
                    "in_d1": in_d1,
                    "in_r2_raw": in_r2_raw,
                    "source_count": source_count,
                })
            );
            return Ok(());
        }
        Some("lookup-ingest-shards") => {
            if positional.is_empty() {
                return Err(
                    "usage: lookup-ingest-shards <shards_dir> [shards_dir2 ...] [--compact]".into(),
                );
            }
            let kernel = build_lookup_kernel(data_dir.as_deref())?;
            // Prevent mid-loop compaction storms during bulk ingestion; compact once at end if requested.
            kernel.set_auto_compact(false);
            let mut total_submitted = 0usize;
            let mut ingested_count = 0usize;
            let mut deduplicated_count = 0usize;
            let mut failed_count = 0usize;
            let mut shards_processed = 0usize;
            for dir in &positional {
                let summary = kernel.ingest_sharded_jsonb_dir_summary(std::path::Path::new(dir))?;
                total_submitted += summary.total_submitted;
                ingested_count += summary.ingested_count;
                deduplicated_count += summary.deduplicated_count;
                failed_count += summary.failed_count;
                shards_processed += summary.shards_processed;
            }
            let mut compacted = false;
            if do_compact && !no_compact {
                kernel.backup_compact()?;
                compacted = true;
            }
            println!(
                "{}",
                serde_json::json!({
                    "total_submitted": total_submitted,
                    "ingested_count": ingested_count,
                    "deduplicated_count": deduplicated_count,
                    "failed_count": failed_count,
                    "shards_processed": shards_processed,
                    "dirs_processed": positional.len(),
                    "compacted": compacted
                })
            );
            return Ok(());
        }
        Some("lookup-compact") => {
            let root_dir = data_dir
                .as_deref()
                .ok_or("lookup-compact requires a disk-backed --data-dir")?;
            let d1_dir = root_dir.join("d1");
            let t0 = Instant::now();
            let before = D1Ledger::inspect_on_disk(&d1_dir);
            let ledger = D1Ledger::open(&d1_dir)?;
            let assets_before = ledger.read_state(|s| s.media_assets.len());
            ledger.force_compact()?;
            let stats = ledger.persistence_stats();
            drop(ledger);
            let after = D1Ledger::inspect_on_disk(&d1_dir);
            let bytes_before = before.snapshot_bytes
                + before.backup_bytes
                + before.wal_bytes
                + before.sealed_wal_bytes;
            let bytes_after = after.snapshot_bytes
                + after.backup_bytes
                + after.wal_bytes
                + after.sealed_wal_bytes;
            println!(
                "{}",
                serde_json::json!({
                    "status": "ok",
                    "media_assets": assets_before,
                    "authoritative_seq": stats.authoritative_seq,
                    "replayed_records": stats.replayed_records,
                    "truncated_torn_tail_bytes": stats.truncated_torn_tail_bytes,
                    "bytes_before": bytes_before,
                    "bytes_after": bytes_after,
                    "reclaimed_bytes": bytes_before.saturating_sub(bytes_after),
                    "elapsed_secs": (t0.elapsed().as_secs_f64() * 100.0).round() / 100.0,
                    "before": before,
                    "after": after
                })
            );
            return Ok(());
        }
        Some("lookup-doctor") => {
            let root_dir = data_dir
                .as_deref()
                .ok_or("lookup-doctor requires a disk-backed --data-dir")?;
            let d1_dir = root_dir.join("d1");
            let r2_dir = root_dir.join("r2");
            let d1 = D1Ledger::inspect_on_disk(&d1_dir);
            let r2_manifest_path = r2_dir.join("lookup").join("shards").join("manifest.json");
            let mut r2_status = serde_json::json!({
                "manifest_exists": r2_manifest_path.exists(),
                "verified_shards": 0,
                "corrupt_shards": [],
                "missing_shards": []
            });
            if r2_manifest_path.exists() {
                if let Ok(raw) = fs::read(&r2_manifest_path) {
                    if let Ok(manifest) = serde_json::from_slice::<ShardedBackupManifest>(&raw) {
                        let mut verified = 0usize;
                        let mut corrupt: Vec<String> = Vec::new();
                        let mut missing: Vec<String> = Vec::new();
                        if verify_shards {
                            let r2 = R2ObjectStore::open_with_cache_limit(&r2_dir, 0)?;
                            for desc in &manifest.shards {
                                match r2.get_bytes(&desc.r2_key)? {
                                    Some(bytes) => {
                                        if sha256_hex(&bytes) == desc.sha256 {
                                            verified += 1;
                                        } else {
                                            corrupt.push(desc.r2_key.clone());
                                        }
                                    }
                                    None => missing.push(desc.r2_key.clone()),
                                }
                            }
                        }
                        r2_status = serde_json::json!({
                            "manifest_exists": true,
                            "shard_count": manifest.shard_count,
                            "total_records": manifest.total_records,
                            "total_bytes": manifest.total_bytes,
                            "total_raw_bytes": manifest.total_raw_bytes,
                            "verified": verify_shards,
                            "verified_shards": verified,
                            "corrupt_shards": corrupt,
                            "missing_shards": missing
                        });
                    }
                }
            }
            let healthy = d1.orphan_temp_files == 0
                && !d1.sealed_wal_exists
                && r2_status["corrupt_shards"]
                    .as_array()
                    .map(|a| a.is_empty())
                    .unwrap_or(true)
                && r2_status["missing_shards"]
                    .as_array()
                    .map(|a| a.is_empty())
                    .unwrap_or(true);
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "healthy": healthy,
                    "d1": d1,
                    "r2": r2_status
                }))?
            );
            return Ok(());
        }
        Some("lookup-backup-shards") => {
            let num_shards = positional
                .first()
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(64);
            let kernel = build_lookup_kernel(data_dir.as_deref())?;
            let manifest = kernel.export_sharded_jsonb_to_r2(num_shards)?;
            if !no_compact {
                kernel.backup_compact()?;
            }
            println!("{}", serde_json::to_string_pretty(&manifest)?);
            return Ok(());
        }
        Some("lookup-restore-shards") => {
            let kernel = build_lookup_kernel(data_dir.as_deref())?;
            let restored = kernel.restore_sharded_jsonb_from_r2()?;
            println!("{}", serde_json::json!({ "restored_records": restored }));
            return Ok(());
        }
        Some("train-weights") => {
            let started = Instant::now();
            let engine = build_direct_shard_engine(data_dir.as_deref());
            let stats = engine.rebuild_weights_sync(max_shards, true)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "runtime": "HEAV3NS-MICRO v1.0.3 (Zero-LLM Traditional ML)",
                    "elapsed_ms": started.elapsed().as_millis(),
                    "stats": stats
                }))?
            );
            return Ok(());
        }
        Some("mood-audit") => {
            let started = Instant::now();
            let engine = build_direct_shard_engine(data_dir.as_deref());
            let stats = engine.rebuild_weights_sync(max_shards, false)?;
            let moods = engine.available_moods();
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "elapsed_ms": started.elapsed().as_millis(),
                    "model_version": stats.model_version,
                    "total_docs": stats.total_docs,
                    "total_shards_loaded": stats.total_shards_loaded,
                    "moods": moods
                }))?
            );
            return Ok(());
        }
        Some("style-audit") => {
            let started = Instant::now();
            let engine = build_direct_shard_engine(data_dir.as_deref());
            let stats = engine.rebuild_weights_sync(max_shards, false)?;
            let styles = engine.available_styles();
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "elapsed_ms": started.elapsed().as_millis(),
                    "model_version": stats.model_version,
                    "total_docs": stats.total_docs,
                    "total_shards_loaded": stats.total_shards_loaded,
                    "styles": styles
                }))?
            );
            return Ok(());
        }
        Some("micro-infer") => {
            let prompt = positional.join(" ");
            if prompt.trim().is_empty() {
                return Err("usage: micro-infer <prompt> [--limit N] [--max-shards N]".into());
            }
            let engine = build_direct_shard_engine(data_dir.as_deref());
            let _ = engine.rebuild_weights_sync(max_shards, false);
            let resp = engine.infer(PseudoInferenceRequest {
                prompt,
                session_id: None,
                limit: Some(limit),
                deduplicate: Some(true),
                diversity_lambda: Some(0.78),
                refine_from_session: Some(false),
                source_filter: None,
                aspect_ratio: None,
                style: None,
                mood: None,
            })?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
            return Ok(());
        }
        _ => {}
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    rt.block_on(async move {
        if std::env::var("DREAMBEES_ADMIN_PASSWORD").is_err() {
            eprintln!(
                "WARNING: DREAMBEES_ADMIN_PASSWORD is not set; using default dev admin password."
            );
        }
        let store = if shard_only {
            let ledger = D1Ledger::new();
            let r2 = R2ObjectStore::new();
            let press = PressBridge::new(r2.clone());
            let service = StoreService::new_with_data_dir(ledger, r2, press, data_dir.clone());
            service.seed_defaults_if_empty()?;
            service
        } else {
            build_store_service(data_dir.as_deref())?
        };
        let app = build_router(store);
        let addr = format!("{host}:{port}");
        let listener = tokio::net::TcpListener::bind(&addr).await?;
        println!("Dreambees Omega × HEAV3NS-MICRO listening on http://{addr}");
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await?;
        Ok::<(), Box<dyn std::error::Error>>(())
    })
}
