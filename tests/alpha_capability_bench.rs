// [LAYER: UI]
//! Reproducible release-mode benchmark and cross-lane isolation suite for Dreambees Alpha's
//! `AlphaCapabilityAdapter` (Baseline vs. Adapted Pass 1 / Pass 2).

use std::sync::Arc;
use std::time::Instant;

use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
};
use chrono::Utc;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tempfile::TempDir;
use tower::ServiceExt;

use dreambees_omega::api::build_router;
use dreambees_omega::core::StoreService;
use dreambees_omega::domain::{
    AciDiscoveryEngine, AciDiscoveryQuery, AlphaCapabilityLane, ComposedRetrievalEngine,
    ComposedRetrievalRequest, CreateProductRequest, IAlphaCapabilityAdapter,
    UpsertMediaAssetRequest, VisualUnderstandingExtractor,
};
use dreambees_omega::infrastructure::{PressBridge, SunburstClient};
use dreambees_omega::ledger::D1Ledger;
use dreambees_omega::storage::R2ObjectStore;

fn build_synthetic_corpus_store(
    count: usize,
    data_dir: Option<std::path::PathBuf>,
) -> StoreService {
    let ledger = D1Ledger::new();
    let r2 = R2ObjectStore::new();
    let press = PressBridge::new(r2.clone());
    let store = StoreService::new_with_data_dir(ledger, r2, press, data_dir);
    store.seed_defaults_if_empty().expect("seed defaults");

    let styles = [
        "anime cyberpunk neon",
        "oil painting baroque cathedral",
        "watercolor botanical garden",
        "cinematic noir rainy alley",
        "minimalist brutalist architecture",
        "synthwave retro sunset highway",
        "ethereal fantasy floating castle",
        "ink wash mountain tea house",
    ];
    let moods = [
        "dramatic glowing night",
        "serene golden hour mist",
        "moody melancholic rain",
        "vibrant euphoric daylight",
        "mysterious twilight fog",
    ];
    let subjects = [
        "silver haired warrior with glowing katana",
        "vintage brass astrolabe on velvet table",
        "fox spirit beside lantern bridge",
        "astronaut gazing at ringed gas giant",
        "glass conservatory filled with orchids",
        "clockwork owl perched on gothic spire",
        "crimson sports coupe under neon billboard",
        "ancient marble library with sunlit dust",
    ];

    let mut batch = Vec::with_capacity(count);
    for i in 0..count {
        let style = styles[i % styles.len()];
        let mood = moods[(i / 3) % moods.len()];
        let subj = subjects[(i / 5) % subjects.len()];
        let id = format!("alpha_img_{i:04}");
        let desc = format!("{style} scene featuring {subj} in {mood}, shot #{i}");
        batch.push(UpsertMediaAssetRequest {
            original_url: format!("https://cdn3.mage.space/creations/cr_{i:04}/image/{id}.jpg"),
            canonical_description: desc.clone(),
            original_prompt: Some(desc),
            visual_attributes: Default::default(),
            prompt_aliases: vec![format!("alias_{}", i % 25)],
            retrieval_tags: vec![
                style.split_whitespace().next().unwrap_or("art").to_string(),
                mood.split_whitespace().next().unwrap_or("calm").to_string(),
            ],
            file_metadata: None,
            source_project: Some("alpha-bench".to_string()),
            source_record_id: Some(id),
            extraction_source: Some("bench".to_string()),
            annotation_method: Some("synthetic".to_string()),
            failure_reason: None,
        });
    }
    let report = store.lookup_kernel().ingest_batch(batch);
    assert_eq!(report.ingested_count, count);
    store
        .micro_engine()
        .rebuild_weights_from_ledger()
        .expect("build weight index");
    store
}

async fn send_req(
    app: &axum::Router,
    req: Request<Body>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let resp = app.clone().oneshot(req).await.expect("router response");
    let status = resp.status();
    let headers = resp.headers().clone();
    let body = resp
        .into_body()
        .collect()
        .await
        .expect("collect body")
        .to_bytes()
        .to_vec();
    (status, headers, body)
}

#[tokio::test]
async fn bench_alpha_capability_adapter_end_to_end() {
    let tmp = TempDir::new().expect("temp dir");
    let store = build_synthetic_corpus_store(1_000, Some(tmp.path().to_path_buf()));
    let app = build_router(store.clone());

    // Write a 1 MiB synthetic PNG fixture for generated media delivery benchmarks
    let gen_dir = SunburstClient::generated_dir(tmp.path());
    std::fs::create_dir_all(&gen_dir).expect("create generated dir");
    let png_name = "bench_1mib.png";
    let mut png_bytes = vec![0x89u8, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    png_bytes.resize(1024 * 1024, 0xAB);
    std::fs::write(gen_dir.join(png_name), &png_bytes).expect("write 1 MiB fixture");

    println!("\n=== DREAMBEES-ALPHA CAPABILITY ADAPTER BENCHMARK (1,000-asset corpus) ===");

    // 1. Styles + Moods burst (32x Studio loads)
    let t0 = Instant::now();
    for _ in 0..32 {
        let s = store.micro_engine().available_styles();
        let m = store.micro_engine().available_moods();
        assert!(!s.is_empty() && !m.is_empty());
    }
    let base_styles_us = t0.elapsed().as_micros();

    // Warm once + 32x adapted via HTTP router
    let _ = send_req(
        &app,
        Request::builder()
            .uri("/api/micro/styles")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let _ = send_req(
        &app,
        Request::builder()
            .uri("/api/micro/moods")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let t1 = Instant::now();
    for _ in 0..32 {
        let (st1, _, _) = send_req(
            &app,
            Request::builder()
                .uri("/api/micro/styles")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        let (st2, _, _) = send_req(
            &app,
            Request::builder()
                .uri("/api/micro/moods")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(st1, StatusCode::OK);
        assert_eq!(st2, StatusCode::OK);
    }
    let adapted_styles_us = t1.elapsed().as_micros();
    println!(
        "[1] 32x Styles+Moods burst:        baseline={base_styles_us} us | adapted={adapted_styles_us} us ({:.2}x)",
        base_styles_us as f64 / adapted_styles_us.max(1) as f64
    );

    // 2. ACI find_similar — 12 DISTINCT cold anchors (Unaccelerated Baseline vs Pass 2 CorpusSemanticAccelerator!)
    let idx_snap = store.micro_engine().index_snapshot();
    let t0 = Instant::now();
    let mut base_top_ids = Vec::with_capacity(12);
    for i in 0..12 {
        let id = format!("alpha_img_{:04}", i * 17);
        let r = AciDiscoveryEngine::find_similar_images(&idx_snap, &id, 8).expect("base similar");
        assert_eq!(r.results.len(), 8);
        base_top_ids.push(r.results[0].image_id.clone());
    }
    let base_similar_cold_us = t0.elapsed().as_micros();

    let t1 = Instant::now();
    for (i, expected_top) in base_top_ids.iter().enumerate() {
        let id = format!("alpha_img_{:04}", i * 17);
        let r = store
            .micro_engine()
            .aci_find_similar(&id, 8)
            .expect("pass2 similar");
        assert_eq!(r.results.len(), 8);
        assert_eq!(&r.results[0].image_id, expected_top);
    }
    let pass2_similar_cold_us = t1.elapsed().as_micros();

    // Also measure 16x warm repeated similar query through router vs unaccelerated baseline
    let sim_body = json!({ "image_id": "alpha_img_0042", "limit": 8 }).to_string();
    let t0 = Instant::now();
    for _ in 0..16 {
        let _ = AciDiscoveryEngine::find_similar_images(&idx_snap, "alpha_img_0042", 8).unwrap();
    }
    let base_similar_warm_us = t0.elapsed().as_micros();

    let (st, _, _) = send_req(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/api/micro/aci/similar")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(sim_body.clone()))
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let t1 = Instant::now();
    for _ in 0..16 {
        let (st, _, _) = send_req(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri("/api/micro/aci/similar")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(sim_body.clone()))
                .unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
    }
    let adapted_similar_warm_us = t1.elapsed().as_micros();
    println!(
        "[2a] 12x DISTINCT cold aci_similar: baseline={base_similar_cold_us} us | pass2={pass2_similar_cold_us} us ({:.2}x)",
        base_similar_cold_us as f64 / pass2_similar_cold_us.max(1) as f64
    );
    println!(
        "[2b] 16x WARM aci_similar burst:   baseline={base_similar_warm_us} us | pass2={adapted_similar_warm_us} us ({:.2}x)",
        base_similar_warm_us as f64 / adapted_similar_warm_us.max(1) as f64
    );

    // 3. ACI understand_image — 200 distinct image IDs (linear scan baseline vs O(1) accelerator)
    let t0 = Instant::now();
    for i in 0..200 {
        let id = format!("alpha_img_{:04}", (i * 5) % 1000);
        let doc = idx_snap.docs.iter().find(|d| d.image_id == id).unwrap();
        let rec = VisualUnderstandingExtractor::analyze_doc(doc);
        assert_eq!(rec.image_id, id);
    }
    let base_understand_200_us = t0.elapsed().as_micros();

    let t1 = Instant::now();
    for i in 0..200 {
        let id = format!("alpha_img_{:04}", (i * 5) % 1000);
        let rec = store
            .micro_engine()
            .aci_understand_image(&id)
            .expect("understand");
        assert_eq!(rec.image_id, id);
    }
    let pass2_understand_200_us = t1.elapsed().as_micros();
    println!(
        "[3] 200x DISTINCT aci_understand:  baseline={base_understand_200_us} us | pass2={pass2_understand_200_us} us ({:.2}x)",
        base_understand_200_us as f64 / pass2_understand_200_us.max(1) as f64
    );

    // 4. ACI compose_retrieve — 16-way concurrent cold stampede + 16x warm burst
    let compose_req = ComposedRetrievalRequest {
        reference_image_id: Some("alpha_img_0010".to_string()),
        instruction: "Keep the framing, make the environment darker cyberpunk neon".to_string(),
        limit: Some(8),
        ..Default::default()
    };
    let t0 = Instant::now();
    for _ in 0..16 {
        let _ =
            ComposedRetrievalEngine::retrieve(&idx_snap, &compose_req).expect("compose_retrieve");
    }
    let base_compose_16_us = t0.elapsed().as_micros();

    let compose_json = json!({
        "reference_image_id": "alpha_img_0010",
        "instruction": "Keep the framing, make the environment darker cyberpunk neon",
        "limit": 8
    })
    .to_string();
    let t1 = Instant::now();
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..16 {
        let app_c = app.clone();
        let body = compose_json.clone();
        set.spawn(async move {
            let (st, _, _) = send_req(
                &app_c,
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/micro/aci/compose-retrieve")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await;
            assert_eq!(st, StatusCode::OK);
        });
    }
    while let Some(res) = set.join_next().await {
        res.unwrap();
    }
    let adapted_compose_cold16_us = t1.elapsed().as_micros();

    let t2 = Instant::now();
    for _ in 0..16 {
        let (st, _, _) = send_req(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri("/api/micro/aci/compose-retrieve")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(compose_json.clone()))
                .unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
    }
    let adapted_compose_warm16_us = t2.elapsed().as_micros();
    println!(
        "[4] 16x aci_compose_retrieve:      baseline={base_compose_16_us} us | cold16={adapted_compose_cold16_us} us ({:.2}x) | warm16={adapted_compose_warm16_us} us ({:.2}x)",
        base_compose_16_us as f64 / adapted_compose_cold16_us.max(1) as f64,
        base_compose_16_us as f64 / adapted_compose_warm16_us.max(1) as f64,
    );

    // 5. GalxLookupKernel::lookup — 16x concurrent cold stampede + 16x warm burst
    let t0 = Instant::now();
    for _ in 0..16 {
        let r = store
            .lookup_kernel()
            .lookup("cyberpunk warrior neon katana", 10)
            .expect("lookup");
        assert!(!r.matches.is_empty());
    }
    let base_lookup_16_us = t0.elapsed().as_micros();

    let lookup_body = json!({ "prompt": "cyberpunk warrior neon katana", "limit": 10 }).to_string();
    let t1 = Instant::now();
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..16 {
        let app_c = app.clone();
        let body = lookup_body.clone();
        set.spawn(async move {
            let (st, _, _) = send_req(
                &app_c,
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/lookup")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await;
            assert_eq!(st, StatusCode::OK);
        });
    }
    while let Some(res) = set.join_next().await {
        res.unwrap();
    }
    let adapted_lookup_cold16_us = t1.elapsed().as_micros();

    let t2 = Instant::now();
    for _ in 0..16 {
        let (st, _, _) = send_req(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri("/api/lookup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(lookup_body.clone()))
                .unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
    }
    let adapted_lookup_warm16_us = t2.elapsed().as_micros();
    println!(
        "[5] 16x D1 lookup burst:           baseline={base_lookup_16_us} us | cold16={adapted_lookup_cold16_us} us ({:.2}x) | warm16={adapted_lookup_warm16_us} us ({:.2}x)",
        base_lookup_16_us as f64 / adapted_lookup_cold16_us.max(1) as f64,
        base_lookup_16_us as f64 / adapted_lookup_warm16_us.max(1) as f64,
    );

    // 6. Zenith3 Eval — 4-way concurrent stampede (coalesced to 1!)
    let t0 = Instant::now();
    for _ in 0..4 {
        let _ = store.micro_engine().aci_run_zenith3_eval(3);
    }
    let base_eval4_us = t0.elapsed().as_micros();

    let t1 = Instant::now();
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..4 {
        let app_c = app.clone();
        set.spawn(async move {
            let (st, _, _) = send_req(
                &app_c,
                Request::builder()
                    .uri("/api/micro/aci/zenith3-eval?k=3")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await;
            assert_eq!(st, StatusCode::OK);
        });
    }
    while let Some(res) = set.join_next().await {
        res.unwrap();
    }
    let adapted_eval4_us = t1.elapsed().as_micros();
    println!(
        "[6] 4x Concurrent zenith3-eval:    baseline={base_eval4_us} us | adapted={adapted_eval4_us} us ({:.2}x)",
        base_eval4_us as f64 / adapted_eval4_us.max(1) as f64
    );

    // 7. Generated 1 MiB PNG delivery (16x reads + ETag 304 + Range 206 + HEAD)
    let t0 = Instant::now();
    for _ in 0..16 {
        let b = store.micro_engine().read_generated_png(png_name).unwrap();
        assert_eq!(b.len(), 1024 * 1024);
    }
    let base_png16_us = t0.elapsed().as_micros();

    let (st, first_headers, first_body) = send_req(
        &app,
        Request::builder()
            .uri(format!("/api/micro/generated/{png_name}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(first_body.len(), 1024 * 1024);
    let etag = first_headers
        .get(header::ETAG)
        .expect("ETag present")
        .to_str()
        .unwrap()
        .to_string();

    let t1 = Instant::now();
    for _ in 0..16 {
        let (st, _, body) = send_req(
            &app,
            Request::builder()
                .uri(format!("/api/micro/generated/{png_name}"))
                .header(header::IF_NONE_MATCH, etag.as_str())
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::NOT_MODIFIED);
        assert!(body.is_empty());
    }
    let adapted_png16_304_us = t1.elapsed().as_micros();

    let (st_range, rh, rbody) = send_req(
        &app,
        Request::builder()
            .uri(format!("/api/micro/generated/{png_name}"))
            .header(header::RANGE, "bytes=0-1023")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st_range, StatusCode::PARTIAL_CONTENT);
    assert_eq!(rbody.len(), 1024);
    assert_eq!(
        rh.get(header::CONTENT_RANGE).unwrap().to_str().unwrap(),
        "bytes 0-1023/1048576"
    );

    let (st_head, hh, hbody) = send_req(
        &app,
        Request::builder()
            .method(Method::HEAD)
            .uri(format!("/api/micro/generated/{png_name}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st_head, StatusCode::OK);
    assert!(hbody.is_empty());
    assert_eq!(
        hh.get(header::CONTENT_LENGTH).unwrap().to_str().unwrap(),
        "1048576"
    );

    println!(
        "[7] 16x 1MiB PNG (vs 304 cached):  baseline={base_png16_us} us | adapted_304={adapted_png16_304_us} us ({:.2}x)",
        base_png16_us as f64 / adapted_png16_304_us.max(1) as f64
    );

    // 8. ACI discover warm burst (16x)
    let disc_q = AciDiscoveryQuery {
        query: "neon cyberpunk samurai".to_string(),
        limit: Some(8),
        ..Default::default()
    };
    let t0 = Instant::now();
    for _ in 0..16 {
        let _ = AciDiscoveryEngine::discover(&idx_snap, &disc_q).unwrap();
    }
    let base_disc_16_us = t0.elapsed().as_micros();
    let disc_body = json!({ "query": "neon cyberpunk samurai", "limit": 8 }).to_string();
    let _ = send_req(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/api/micro/aci/discover")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(disc_body.clone()))
            .unwrap(),
    )
    .await;
    let t1 = Instant::now();
    for _ in 0..16 {
        let (st, _, _) = send_req(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri("/api/micro/aci/discover")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(disc_body.clone()))
                .unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
    }
    let adapted_disc_16_us = t1.elapsed().as_micros();
    println!(
        "[8] 16x aci_discover warm burst:   baseline={base_disc_16_us} us | adapted={adapted_disc_16_us} us ({:.2}x)",
        base_disc_16_us as f64 / adapted_disc_16_us.max(1) as f64
    );

    let stats = store.capability().cache_stats();
    println!("Cache stats: {stats:?}");
    assert!(stats.single_flight_coalesced >= 15);
}

#[tokio::test]
async fn test_alpha_lane_isolation_and_multi_epoch_coherence() {
    let store = build_synthetic_corpus_store(40, None);
    let app = build_router(store.clone());
    let cap = Arc::clone(store.capability());

    // 1. Saturate EvalAndRebuild lane (4 / 4 permits held)
    let mut held = Vec::new();
    for _ in 0..4 {
        held.push(
            cap.try_acquire(AlphaCapabilityLane::EvalAndRebuild)
                .expect("acquire eval permit"),
        );
    }

    // Request on EvalAndRebuild MUST shed with HTTP 429 + Retry-After + X-Capability-Lane
    let (st_shed, hdr_shed, body_shed) = send_req(
        &app,
        Request::builder()
            .uri("/api/micro/aci/eval?k=3")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st_shed, StatusCode::TOO_MANY_REQUESTS);
    assert!(hdr_shed.contains_key(header::RETRY_AFTER));
    assert_eq!(
        hdr_shed.get("x-capability-lane").unwrap().to_str().unwrap(),
        "eval_and_rebuild"
    );
    let shed_json: Value = serde_json::from_slice(&body_shed).unwrap();
    assert_eq!(shed_json["lane"], "eval_and_rebuild");

    // Control (/healthz), StorefrontRead (/api/catalog), and CommerceWrite (/api/cart) MUST stay unaffected!
    let (st_health, hdr_health, _) = send_req(
        &app,
        Request::builder()
            .uri("/healthz")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st_health, StatusCode::OK);
    assert_eq!(
        hdr_health
            .get("x-capability-lane")
            .unwrap()
            .to_str()
            .unwrap(),
        "control"
    );

    let (st_cat, hdr_cat, cat_body1) = send_req(
        &app,
        Request::builder()
            .uri("/api/catalog")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st_cat, StatusCode::OK);
    assert_eq!(
        hdr_cat.get("x-capability-lane").unwrap().to_str().unwrap(),
        "storefront_read"
    );

    let (st_cart, hdr_cart, _) = send_req(
        &app,
        Request::builder()
            .uri("/api/cart")
            .header("x-cart-token", "bench-guest-1")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st_cart, StatusCode::OK);
    assert_eq!(
        hdr_cart.get("x-capability-lane").unwrap().to_str().unwrap(),
        "commerce_write"
    );

    drop(held);

    // 2. Storefront epoch coherence: creating a product immediately surfaces in /api/catalog
    let cat1: Value = serde_json::from_slice(&cat_body1).unwrap();
    let initial_products = cat1["products"].as_array().unwrap().len();
    let epoch_before = cap.store_epoch();
    store
        .create_product(CreateProductRequest {
            sku: "ZENITH-CAP-001".to_string(),
            slug: None,
            title: "Zenith Epoch Coherence Tee".to_string(),
            description: "Proves instant store_epoch cache invalidation".to_string(),
            category: "Apparel".to_string(),
            price_cents: 4200,
            compare_at_price_cents: None,
            stock_quantity: 10,
            image_url: None,
            tags: vec!["zenith".to_string()],
            status: None,
            featured: true,
        })
        .expect("create product");
    assert!(cap.store_epoch() > epoch_before);
    let (st_cat2, _, cat_body2) = send_req(
        &app,
        Request::builder()
            .uri("/api/catalog")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st_cat2, StatusCode::OK);
    let cat2: Value = serde_json::from_slice(&cat_body2).unwrap();
    assert_eq!(
        cat2["products"].as_array().unwrap().len(),
        initial_products + 1
    );

    // 3. Lookup epoch coherence: ingesting a brand-new lookup asset surfaces immediately on next /api/lookup
    let unique_term = "hyperionquantumprism777";
    let (st_lk1, _, lk_body1) = send_req(
        &app,
        Request::builder()
            .uri(format!("/api/lookup?q={unique_term}&limit=5"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st_lk1, StatusCode::OK);
    let lk1: Value = serde_json::from_slice(&lk_body1).unwrap();
    assert_eq!(lk1["matches"].as_array().unwrap().len(), 0);

    let lk_epoch_before = cap.lookup_epoch();
    store
        .lookup_kernel()
        .ingest_asset(UpsertMediaAssetRequest {
            original_url: "https://cdn3.mage.space/creations/cr_q777/image/q777_img.jpg"
                .to_string(),
            canonical_description: format!("Rare {unique_term} crystalline sculpture at dusk"),
            original_prompt: Some(format!("Rare {unique_term} crystalline sculpture at dusk")),
            visual_attributes: Default::default(),
            prompt_aliases: vec![],
            retrieval_tags: vec![unique_term.to_string()],
            file_metadata: None,
            source_project: Some("coherence-test".to_string()),
            source_record_id: Some(format!("rec_{}", Utc::now().timestamp())),
            extraction_source: Some("test".to_string()),
            annotation_method: Some("test".to_string()),
            failure_reason: None,
        })
        .expect("ingest asset");
    assert!(cap.lookup_epoch() > lk_epoch_before);

    let (st_lk2, _, lk_body2) = send_req(
        &app,
        Request::builder()
            .uri(format!("/api/lookup?q={unique_term}&limit=5"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(st_lk2, StatusCode::OK);
    let lk2: Value = serde_json::from_slice(&lk_body2).unwrap();
    assert_eq!(lk2["matches"].as_array().unwrap().len(), 1);
    assert_eq!(lk2["matches"][0]["image_id"], "q777_img");
}
