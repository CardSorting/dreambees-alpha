// [LAYER: UI]
//! Integration tests for the GALX Pseudo-Inference Lookup Kernel,
//! Mage.space URL trace recovery, deduplication, WAL persistence, and HTTP API.

use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tempfile::tempdir;
use tower::ServiceExt;

use dreambees_omega::api::build_router;
use dreambees_omega::domain::{
    decode_jsonb_shard, discover_mage_urls_in_text, encode_jsonb_shard, parse_mage_url, EvalCase,
    ExtractionStatus, FileMetadata, UpsertMediaAssetRequest, VisualAttributes, SEED_ASSET_URL,
    SEED_CREATION_ID, SEED_IMAGE_ID,
};
use dreambees_omega::{build_lookup_kernel, build_store_service};

async fn body_json(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn seed_asset_trace_and_synonym_retrieval() {
    let trace = parse_mage_url(SEED_ASSET_URL).expect("seed URL should parse");
    assert_eq!(trace.cdn_host, "cdn3.mage.space");
    assert_eq!(trace.creation_id, SEED_CREATION_ID);
    assert_eq!(trace.image_id, SEED_IMAGE_ID);
    assert_eq!(trace.file_format, "jpg");
    assert_eq!(
        trace.object_path,
        format!("creations/{SEED_CREATION_ID}/image/{SEED_IMAGE_ID}.jpg")
    );

    let kernel = build_lookup_kernel(None).expect("in-memory lookup kernel");
    let seed = kernel.get_asset(SEED_IMAGE_ID).expect("seed asset present");
    assert_eq!(seed.creation_id, SEED_CREATION_ID);
    assert_eq!(seed.status, ExtractionStatus::Indexed);

    let queries = [
        "white-haired android with red glasses",
        "silver-haired cybernetic woman with red tinted eyewear",
        "anime cyborg girl in black armor",
        "red-eyed futuristic robot portrait",
    ];
    for q in queries {
        let resp = kernel.lookup(q, 5).expect("lookup should succeed");
        assert!(!resp.matches.is_empty(), "expected matches for query '{q}'");
        assert_eq!(
            resp.matches[0].image_id, SEED_IMAGE_ID,
            "expected seed asset to rank first for query '{q}'"
        );
        assert!(resp.matches[0].score > 0.1);
    }
}

#[test]
fn deduplication_preserves_source_references_and_original_prompt() {
    let kernel = build_lookup_kernel(None).expect("in-memory lookup kernel");
    let url1 = "https://cdn3.mage.space/creations/CreatorA/image/abc123def456.jpg";
    let url2 = "https://cdn2.mage.space/creations/CreatorB/image/xyz999.jpg";

    let first = kernel
        .ingest_asset(UpsertMediaAssetRequest {
            original_url: url1.to_string(),
            source_project: Some("project-alpha".to_string()),
            source_record_id: Some("rec-01".to_string()),
            file_metadata: Some(FileMetadata {
                file_format: "jpg".to_string(),
                width: Some(1024),
                height: Some(1024),
                file_size_bytes: Some(204_800),
                content_hash: Some("sha256:deadbeef".to_string()),
                perceptual_hash: Some("dhash:0011223344556677".to_string()),
            }),
            original_prompt: Some("golden mechanical owl in clockwork library".to_string()),
            canonical_description:
                "Golden mechanical owl perched inside a dimly lit clockwork library.".to_string(),
            visual_attributes: VisualAttributes::default(),
            prompt_aliases: vec!["brass automaton owl in library".to_string()],
            retrieval_tags: vec!["owl".to_string(), "clockwork".to_string()],
            extraction_source: Some("alpha-export".to_string()),
            annotation_method: Some("test-v1".to_string()),
            failure_reason: None,
        })
        .expect("first ingest");

    // Second ingest with a different URL/project but identical content_hash deduplicates into first.
    let second = kernel
        .ingest_asset(UpsertMediaAssetRequest {
            original_url: url2.to_string(),
            source_project: Some("project-beta".to_string()),
            source_record_id: Some("rec-99".to_string()),
            file_metadata: Some(FileMetadata {
                file_format: "jpg".to_string(),
                width: Some(1024),
                height: Some(1024),
                file_size_bytes: Some(204_800),
                content_hash: Some("sha256:deadbeef".to_string()),
                perceptual_hash: Some("dhash:0011223344556677".to_string()),
            }),
            original_prompt: None,
            canonical_description:
                "Golden mechanical owl perched inside a dimly lit clockwork library.".to_string(),
            visual_attributes: VisualAttributes::default(),
            prompt_aliases: vec!["brass automaton owl in library".to_string()],
            retrieval_tags: vec!["owl".to_string(), "clockwork".to_string()],
            extraction_source: Some("beta-export".to_string()),
            annotation_method: Some("test-v1".to_string()),
            failure_reason: None,
        })
        .expect("deduplicated ingest");

    assert_eq!(second.image_id, first.image_id);
    assert_eq!(second.source_references.len(), 2);
    assert_eq!(
        second.original_prompt.as_deref(),
        Some("golden mechanical owl in clockwork library")
    );
}

#[test]
fn failed_extraction_is_recorded_and_resumable() {
    let kernel = build_lookup_kernel(None).expect("in-memory lookup kernel");
    let url = "https://cdn3.mage.space/creations/CreatorF/image/failed0001.png";

    let failed = kernel
        .ingest_asset(UpsertMediaAssetRequest {
            original_url: url.to_string(),
            source_project: Some("project-gamma".to_string()),
            source_record_id: Some("rec-fail".to_string()),
            file_metadata: None,
            original_prompt: None,
            canonical_description: String::new(),
            visual_attributes: VisualAttributes::default(),
            prompt_aliases: vec![],
            retrieval_tags: vec![],
            extraction_source: None,
            annotation_method: None,
            failure_reason: Some("403 Forbidden from origin".to_string()),
        })
        .expect("failure record should persist");

    assert_eq!(
        failed.status,
        ExtractionStatus::Failed {
            reason: "403 Forbidden from origin".to_string()
        }
    );

    // Rerun succeeds and marks asset Indexed while keeping original source reference.
    let recovered = kernel
        .ingest_asset(UpsertMediaAssetRequest {
            original_url: url.to_string(),
            source_project: Some("project-gamma".to_string()),
            source_record_id: Some("rec-fail".to_string()),
            file_metadata: None,
            original_prompt: None,
            canonical_description: "Neon skyline over rain-slicked cyberpunk alley.".to_string(),
            visual_attributes: VisualAttributes::default(),
            prompt_aliases: vec!["rainy cyberpunk city street".to_string()],
            retrieval_tags: vec!["cyberpunk".to_string(), "neon".to_string()],
            extraction_source: None,
            annotation_method: None,
            failure_reason: None,
        })
        .expect("recovery rerun");

    assert_eq!(recovered.status, ExtractionStatus::Indexed);
    assert_eq!(recovered.source_references.len(), 1);
    let hits = kernel.lookup("rainy cyberpunk alley", 5).unwrap();
    assert_eq!(hits.matches[0].image_id, "failed0001");
}

#[test]
fn rebuild_index_and_wal_persistence_round_trip() {
    let dir = tempdir().expect("tempdir");
    {
        let kernel = build_lookup_kernel(Some(dir.path())).expect("open kernel");
        let bytes = b"synthetic-jpeg-payload";
        let key = kernel
            .cache_raw_media_bytes(SEED_IMAGE_ID, bytes)
            .expect("cache raw bytes");
        assert!(key.starts_with("lookup/media/"));
        let rebuilt = kernel.rebuild_index().expect("rebuild index");
        assert!(rebuilt >= 1);
    }

    // Reopen from disk and verify WAL + R2 state survived.
    let reopened = build_lookup_kernel(Some(dir.path())).expect("reopen kernel");
    let seed = reopened.get_asset(SEED_IMAGE_ID).expect("seed recovered");
    assert!(seed.file_metadata.content_hash.is_some());
    assert_eq!(seed.file_metadata.file_size_bytes, Some(22));
    let cached = reopened
        .get_cached_raw_media_bytes(SEED_IMAGE_ID)
        .expect("read cached")
        .expect("bytes present");
    assert_eq!(cached, b"synthetic-jpeg-payload");
}

#[tokio::test]
async fn http_api_lookup_and_admin_endpoints_end_to_end() {
    let store = build_store_service(None).expect("in-memory store");
    let app = build_router(store);

    // Public GET /api/lookup
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/lookup?q=white-haired%20android%20with%20red%20glasses&limit=5")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp).await;
    assert_eq!(json["matches"][0]["image_id"], SEED_IMAGE_ID);

    // Public POST /api/lookup
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/lookup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "prompt": "anime cyborg girl in black armor", "limit": 3 }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let json = body_json(resp).await;
    assert_eq!(json["matches"][0]["image_id"], SEED_IMAGE_ID);

    // Public GET /api/lookup/assets/:image_id
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("/api/lookup/assets/{SEED_IMAGE_ID}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let asset = body_json(resp).await;
    assert_eq!(asset["creation_id"], SEED_CREATION_ID);

    // Login as seeded admin to test admin lookup routes
    let login_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "email": "admin@dreambees.local",
                        "password": std::env::var("DREAMBEES_ADMIN_PASSWORD")
                            .unwrap_or_else(|_| "admin12345".to_string())
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(login_resp.status(), StatusCode::OK);
    let login_json = body_json(login_resp).await;
    let token = login_json["token"].as_str().unwrap().to_string();

    // Admin resolve-url
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/lookup/resolve-url")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::from(json!({ "url": SEED_ASSET_URL }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let trace_json = body_json(resp).await;
    assert_eq!(trace_json["image_id"], SEED_IMAGE_ID);

    // Admin rebuild
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/lookup/rebuild")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let rebuild_json = body_json(resp).await;
    assert!(rebuild_json["rebuilt"].as_u64().unwrap() >= 1);

    // Admin batch ingest
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/lookup/batch")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::from(
                    json!({
                        "assets": [
                            {
                                "original_url": "https://cdn3.mage.space/creations/CreatorBatch1/image/batchimg001.jpg",
                                "source_project": "batch-test",
                                "canonical_description": "Cyberpunk samurai standing on a neon rooftop in rain.",
                                "prompt_aliases": ["neon samurai on rainy rooftop"],
                                "retrieval_tags": ["samurai", "cyberpunk", "neon"]
                            }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let batch_json = body_json(resp).await;
    assert_eq!(batch_json["ingested_count"], 1);
    assert_eq!(batch_json["failed_count"], 0);

    // Admin corpus stats
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/admin/lookup/stats")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let stats_json = body_json(resp).await;
    assert!(stats_json["total_assets"].as_u64().unwrap() >= 2);

    // Admin retrieval eval
    let resp = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/admin/lookup/eval")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::from(
                    json!({
                        "k": 3,
                        "cases": [
                            {
                                "query": "white-haired android with red glasses",
                                "expected_image_ids": [SEED_IMAGE_ID]
                            },
                            {
                                "query": "neon samurai on rainy rooftop",
                                "expected_image_ids": ["batchimg001"]
                            }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let eval_json = body_json(resp).await;
    assert_eq!(eval_json["total_cases"], 2);
    assert_eq!(eval_json["hit_at_1_rate"], 1.0);
}

#[test]
fn batch_ingestion_corpus_stats_and_retrieval_evaluation() {
    let kernel = build_lookup_kernel(None).expect("in-memory lookup kernel");

    let manifest = json!({
        "assets": [
            {
                "original_url": "https://cdn3.mage.space/creations/CreatorC1/image/cyberowl01.png",
                "source_project": "corpus-export-1",
                "source_record_id": "row-1",
                "original_prompt": "clockwork brass owl perched on ancient books",
                "canonical_description": "Mechanical brass owl perched on a stack of leather-bound books in warm candlelight.",
                "prompt_aliases": ["steampunk mechanical owl in library"],
                "retrieval_tags": ["owl", "steampunk", "clockwork"]
            },
            {
                "original_url": "https://invalid.example.com/not-mage.png",
                "canonical_description": "Should fail URL validation without aborting batch"
            },
            {
                "original_url": SEED_ASSET_URL,
                "source_project": "corpus-export-1",
                "source_record_id": "row-seed-dup",
                "canonical_description": "Anime-style cybernetic woman with silver-white hair, red eyes, red tinted round glasses, mechanical facial implants and glossy black futuristic armor with red accents.",
                "prompt_aliases": ["White-haired futuristic robot girl."]
            }
        ]
    })
    .to_string();

    let report = kernel
        .ingest_from_manifest_json(&manifest)
        .expect("manifest JSON parses");
    assert_eq!(report.total_submitted, 3);
    assert_eq!(report.ingested_count, 2);
    assert_eq!(report.deduplicated_count, 1);
    assert_eq!(report.failed_count, 1);

    let stats = kernel.corpus_stats();
    assert_eq!(stats.total_assets, 2);
    assert_eq!(stats.indexed_count, 2);
    assert_eq!(stats.assets_with_original_prompt, 1);
    assert!(stats.total_source_references >= 3);

    let eval_cases = vec![
        EvalCase {
            query: "white-haired android with red glasses".to_string(),
            expected_image_ids: vec![SEED_IMAGE_ID.to_string()],
        },
        EvalCase {
            query: "steampunk mechanical owl on books".to_string(),
            expected_image_ids: vec!["cyberowl01".to_string()],
        },
    ];
    let eval = kernel
        .evaluate_retrieval(&eval_cases, 3)
        .expect("eval succeeds");
    assert_eq!(eval.total_cases, 2);
    assert_eq!(eval.hit_at_1_rate, 1.0);
    assert_eq!(eval.mean_recall_at_k, 1.0);
}

#[test]
fn workspace_directory_scan_discovers_mage_traces() {
    let text = format!(
        "See asset [seed]({SEED_ASSET_URL}) and duplicate {SEED_ASSET_URL} plus https://cdn2.mage.space/creations/C99/image/img99.webp."
    );
    let traces = discover_mage_urls_in_text(&text);
    assert_eq!(traces.len(), 2);
    assert_eq!(traces[0].image_id, SEED_IMAGE_ID);
    assert_eq!(traces[1].image_id, "img99");

    let kernel = build_lookup_kernel(None).expect("in-memory kernel");
    let refs = kernel
        .scan_directory_for_mage_traces(std::path::Path::new("lookup.md"))
        .expect("scan lookup.md");
    assert!(refs.iter().any(|r| r.original_url == SEED_ASSET_URL));
}

#[test]
fn sharded_jsonb_export_restore_and_streaming_dir_ingest() {
    let dir = tempdir().expect("tempdir");
    let shards_dir = dir.path().join("ingest_shards");
    std::fs::create_dir_all(&shards_dir).unwrap();

    // Write two binary JSONB request shards.
    let shard0 = vec![UpsertMediaAssetRequest {
        original_url: "https://cdn3.mage.space/creations/CShard/image/shardimg01.jpg".to_string(),
        source_project: Some("sharded-test".to_string()),
        source_record_id: Some("s0-1".to_string()),
        file_metadata: None,
        original_prompt: Some("emerald crystal dragon".to_string()),
        canonical_description: "Emerald crystal dragon perched on obsidian cliff.".to_string(),
        visual_attributes: VisualAttributes::default(),
        prompt_aliases: vec![],
        retrieval_tags: vec!["dragon".to_string()],
        extraction_source: None,
        annotation_method: None,
        failure_reason: None,
    }];
    let shard1 = vec![UpsertMediaAssetRequest {
        original_url: "https://cdn3.mage.space/creations/CShard/image/shardimg02.jpg".to_string(),
        source_project: Some("sharded-test".to_string()),
        source_record_id: Some("s1-1".to_string()),
        file_metadata: None,
        original_prompt: Some("golden clockwork phoenix".to_string()),
        canonical_description: "Golden clockwork phoenix rising in embers.".to_string(),
        visual_attributes: VisualAttributes::default(),
        prompt_aliases: vec![],
        retrieval_tags: vec!["phoenix".to_string()],
        extraction_source: None,
        annotation_method: None,
        failure_reason: None,
    }];

    let b0 = encode_jsonb_shard(&shard0).unwrap();
    let b1 = encode_jsonb_shard(&shard1).unwrap();
    let decoded0: Vec<UpsertMediaAssetRequest> = decode_jsonb_shard(&b0).unwrap();
    assert_eq!(decoded0.len(), 1);

    std::fs::write(shards_dir.join("shard_0000.jsonb"), b0).unwrap();
    std::fs::write(shards_dir.join("shard_0001.jsonb"), b1).unwrap();

    let kernel = build_lookup_kernel(Some(dir.path())).expect("open kernel");
    let report = kernel
        .ingest_sharded_jsonb_dir(&shards_dir)
        .expect("streaming sharded ingest");
    assert_eq!(report.total_submitted, 2);
    assert_eq!(report.ingested_count, 2);
    assert_eq!(report.failed_count, 0);

    // Export to R2 sharded JSONB backup (16 shards) and restore into a fresh ledger.
    let manifest = kernel
        .export_sharded_jsonb_to_r2(16)
        .expect("export sharded JSONB to R2");
    assert_eq!(manifest.total_records, 3); // seed + 2 ingested
    assert!(!manifest.shards.is_empty());

    // Delete one asset from D1, then restore from R2 sharded JSONB backup.
    kernel.delete_asset("shardimg01").unwrap();
    assert!(kernel.get_asset("shardimg01").is_err());

    let restored = kernel
        .restore_sharded_jsonb_from_r2()
        .expect("restore from R2 shards");
    assert_eq!(restored, 3);
    let recovered = kernel.get_asset("shardimg01").expect("restored asset");
    assert_eq!(
        recovered.original_prompt.as_deref(),
        Some("emerald crystal dragon")
    );

    // Tamper with a shard on disk and verify SHA-256 integrity check rejects it.
    let first_shard_path = dir.path().join("r2").join(&manifest.shards[0].r2_key);
    let mut tampered = std::fs::read(&first_shard_path).unwrap();
    let last_idx = tampered.len() - 1;
    tampered[last_idx] ^= 0xff;
    std::fs::write(&first_shard_path, tampered).unwrap();

    drop(kernel);
    let reopened = build_lookup_kernel(Some(dir.path())).expect("reopen kernel");
    let err = reopened
        .restore_sharded_jsonb_from_r2()
        .expect_err("tampered shard must fail checksum verification");
    assert!(err.to_string().contains("checksum mismatch"));
}

#[test]
fn parse_resize_mage_space_url_decodes_underlying_cdn_trace() {
    let url = "https://resize.mage.space/plain/dpr:2/width:700/aHR0cHM6Ly9jZG4zLm1hZ2Uuc3BhY2UvY3JlYXRpb25zLzFVNzF3M0dCUnRVUGp2WWFScmE0M0dPWXlZbDIvaW1hZ2UvMjgyZmU2NDhlMDFkNjc4MmYzNmUzYmRiZDk2YmUzYWQuanBn.webp";
    let trace =
        dreambees_omega::domain::lookup::parse_mage_url(url).expect("decode resize.mage.space URL");
    assert_eq!(trace.cdn_host, "cdn3.mage.space");
    assert_eq!(trace.creation_id, "1U71w3GBRtUPjvYaRra43GOYyYl2");
    assert_eq!(trace.image_id, "282fe648e01d6782f36e3bdbd96be3ad");
    assert_eq!(trace.file_format, "jpg");
}

#[test]
fn galx_kernel_ingests_pixai_glxb_v1_shard_directory() {
    let dir = tempdir().expect("tempdir");
    let shards_dir = dir.path().join("pixai_shards");
    std::fs::create_dir_all(&shards_dir).unwrap();

    // Build a GLXB v1 shard matching `pixai_crawler/extractor.py` output.
    let record = serde_json::json!({
        "id": "2069181963206718028",
        "mediaId": "778711129436147307",
        "url": "https://images-ng.pixai.art/images/orig/ed3076a3-2cb7-4bf7-9022-23b7f08a44ca",
        "original_url": "https://images-ng.pixai.art/images/orig/ed3076a3-2cb7-4bf7-9022-23b7f08a44ca",
        "title": "Angel Portrait",
        "prompt": "watercolor pastel anime angel girl with white hair and wings",
        "username": "pix_artist",
        "source_project": "https://pixai.art/tags/artwork/original",
        "source_record_id": "https://pixai.art/artwork/2069181963206718028",
        "file_metadata": {
            "file_format": "webp",
            "width": 1232,
            "height": 1632,
            "file_size_bytes": 123456,
            "content_hash": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "perceptual_hash": "LKO2?U%2Tw=w"
        },
        "original_prompt": "watercolor pastel anime angel girl with white hair and wings",
        "canonical_description": "watercolor pastel anime angel girl with white hair and wings",
        "visual_attributes": {},
        "prompt_aliases": [],
        "retrieval_tags": ["original", "watercolor", "angel"],
        "extraction_source": "https://pixai.art/artwork/2069181963206718028",
        "annotation_method": "pixai_turbo_stream_ssr",
        "failure_reason": null
    });
    let payload = serde_json::to_vec(&record).unwrap();
    let mut shard = Vec::new();
    shard.extend_from_slice(b"GLXB");
    shard.extend_from_slice(&1u16.to_le_bytes());
    shard.extend_from_slice(&1u32.to_le_bytes());
    shard.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    shard.extend_from_slice(&payload);
    std::fs::write(shards_dir.join("shard_0000.jsonb"), shard).unwrap();

    let kernel = build_lookup_kernel(Some(dir.path())).expect("build lookup kernel");
    let report = kernel
        .ingest_sharded_jsonb_dir(&shards_dir)
        .expect("ingest pixai GLXB v1 shard directory");
    assert_eq!(report.total_submitted, 1);
    assert_eq!(report.ingested_count, 1);
    assert_eq!(report.failed_count, 0);

    let response = kernel
        .lookup("watercolor anime angel white hair", 5)
        .expect("lookup ingested pixai artwork");
    assert!(!response.matches.is_empty());
    assert_eq!(
        response.matches[0].original_url,
        "https://images-ng.pixai.art/images/orig/ed3076a3-2cb7-4bf7-9022-23b7f08a44ca"
    );
}
