// [LAYER: UI]
//! End-to-end tests for embedded HEAV3NS-MICRO zero-LLM pseudo-inference,
//! direct GLXB shard weight building, GLXW persistence, deduplication, and HTTP API.

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use chrono::Utc;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tempfile::TempDir;
use tower::ServiceExt;

use dreambees_omega::api::build_router;
use dreambees_omega::domain::{
    encode_compressed_jsonb_shard, seed_media_asset_record, AnnotationProvenance,
    DerivedRetrievalIndex, ExtractionStatus, FileMetadata, InvertedWeightIndex, MediaAssetRecord,
    ShardDescriptor, ShardedBackupManifest, SourceReference, VisualAttributes, WeightIndexBuilder,
    WeightModelConfig, WeightedQueryParams, LOOKUP_SCHEMA_VERSION,
};
use dreambees_omega::infrastructure::{
    build_weights_from_r2_shards, load_cached_weights, save_cached_weights,
};
use dreambees_omega::plumbing::crypto::sha256_hex;
use dreambees_omega::{build_direct_shard_engine, build_store_service};

fn make_asset(
    id: &str,
    url: &str,
    prompt: &str,
    desc: &str,
    content_hash: Option<&str>,
) -> MediaAssetRecord {
    let now = Utc::now();
    MediaAssetRecord {
        image_id: id.to_string(),
        creation_id: format!("cr_{id}"),
        original_url: url.to_string(),
        object_path: format!("creations/cr_{id}/image/{id}.jpg"),
        source_references: vec![SourceReference {
            source_project: "test-shard".to_string(),
            record_id: id.to_string(),
            original_url: url.to_string(),
            discovered_at: now,
        }],
        file_metadata: FileMetadata {
            file_format: "jpg".to_string(),
            width: Some(1024),
            height: Some(1024),
            file_size_bytes: Some(204_800),
            content_hash: content_hash.map(ToString::to_string),
            perceptual_hash: None,
        },
        original_prompt: Some(prompt.to_string()),
        canonical_description: desc.to_string(),
        visual_attributes: VisualAttributes::default(),
        prompt_aliases: Vec::new(),
        retrieval_tags: Vec::new(),
        derived_index: DerivedRetrievalIndex::default(),
        provenance: AnnotationProvenance {
            schema_version: LOOKUP_SCHEMA_VERSION,
            extraction_source: "test".to_string(),
            annotation_method: "test".to_string(),
            extracted_at: now,
            annotated_at: Some(now),
            indexed_at: Some(now),
        },
        status: ExtractionStatus::Indexed,
        updated_at: now,
    }
}

#[test]
fn traditional_ml_weights_rank_deduplicate_and_recover_typos() {
    let mut builder = WeightIndexBuilder::new(WeightModelConfig::default());

    let seed = seed_media_asset_record(Utc::now());
    let dup_by_hash = make_asset(
        "dup_cyber_girl",
        "https://cdn3.mage.space/creations/abc/image/dup_cyber_girl.jpg",
        "Anime-style cybernetic woman with silver-white hair, red eyes, red tinted round glasses",
        "Anime-style cybernetic woman with silver-white hair, red eyes, red tinted round glasses",
        seed.file_metadata.content_hash.as_deref(),
    );
    let near_dup = make_asset(
        "near_dup_cyber",
        "https://cdn3.mage.space/creations/def/image/near_dup_cyber.jpg",
        "Anime-style cybernetic woman with silver-white hair, red eyes, red tinted round glasses, mechanical facial implants and glossy black futuristic armor with red accents",
        "Anime-style cybernetic woman with silver-white hair, red eyes, red tinted round glasses, mechanical facial implants and glossy black futuristic armor with red accents",
        Some("different-hash-but-near-dup"),
    );
    let pizza = make_asset(
        "pizza_chalk",
        "https://ideogram.ai/assets/image/balanced/response/pizza_chalk@2k",
        "Whimsical blackboard illustration featuring playful pizza typography on dark chalkboard",
        "Whimsical blackboard illustration featuring playful pizza typography on dark chalkboard",
        Some("hash_pizza"),
    );

    assert!(builder.ingest_record(0, &seed));
    // Exact content_hash match deduplicated at index time if seed had one; near_dup kept for query-time dedup
    let _ = builder.ingest_record(0, &dup_by_hash);
    assert!(builder.ingest_record(1, &near_dup));
    assert!(builder.ingest_record(2, &pizza));

    let index = builder.finalize(5);
    assert!(index.docs.len() >= 2);

    // Query with a deliberate typo ("cybrnetic" -> fuzzy Levenshtein recovery) + synonym ("white", "android")
    let out = index
        .infer(&WeightedQueryParams {
            prompt: "white haired cybrnetic android with red glasses".to_string(),
            context_terms: Vec::new(),
            limit: 5,
            deduplicate: true,
            diversity_lambda: 0.78,
            source_filter: None,
            aspect_ratio: None,
            style: None,
            mood: None,
        })
        .expect("infer should succeed");

    assert!(!out.results.is_empty());
    assert_eq!(out.results[0].image_id, seed.image_id);
    assert!(out.results[0].likeness_pct > 45.0);
    assert!(
        out.fuzzy_recoveries
            .iter()
            .any(|(q, matched)| q == "cybrnetic" && matched == "cybernetic"),
        "expected Levenshtein fuzzy recovery for 'cybrnetic', got {:?}",
        out.fuzzy_recoveries
    );

    // GLXW compressed binary roundtrip
    let encoded = index.encode_glxw().expect("encode GLXW");
    let decoded = InvertedWeightIndex::decode_glxw(&encoded).expect("decode GLXW");
    assert_eq!(decoded.docs.len(), index.docs.len());
    assert_eq!(decoded.terms.len(), index.terms.len());
}

#[test]
fn direct_r2_shard_loader_and_glxw_cache_work_without_d1() {
    let tmp = TempDir::new().expect("temp dir");
    let shards_dir = tmp.path().join("r2").join("lookup").join("shards");
    std::fs::create_dir_all(&shards_dir).expect("create shards dir");

    let recs = vec![
        seed_media_asset_record(Utc::now()),
        make_asset(
            "neon_samurai_01",
            "https://ideogram.ai/assets/image/balanced/response/neon_samurai_01@2k",
            "Neon cyberpunk samurai standing in rain at night with glowing katana",
            "Neon cyberpunk samurai standing in rain at night with glowing katana",
            Some("hash_samurai"),
        ),
    ];
    let (shard_bytes, raw_len, compressed) =
        encode_compressed_jsonb_shard(&recs).expect("encode GLXB v2 shard");
    let shard_path = shards_dir.join("shard_0000.jsonb");
    std::fs::write(&shard_path, &shard_bytes).expect("write shard");

    let manifest = ShardedBackupManifest {
        schema_version: LOOKUP_SCHEMA_VERSION,
        shard_count: 1,
        total_records: recs.len(),
        total_bytes: shard_bytes.len(),
        total_raw_bytes: raw_len,
        created_at: Utc::now(),
        shards: vec![ShardDescriptor {
            shard_id: 0,
            r2_key: "lookup/shards/shard_0000.jsonb".to_string(),
            record_count: recs.len(),
            byte_size: shard_bytes.len(),
            raw_byte_size: raw_len,
            compressed,
            sha256: sha256_hex(&shard_bytes),
        }],
    };
    std::fs::write(
        shards_dir.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .expect("write manifest");

    let mut progress_hits = 0usize;
    let built = build_weights_from_r2_shards(tmp.path(), None, |done, total, _docs| {
        assert_eq!(done, 1);
        assert_eq!(total, 1);
        progress_hits += 1;
    })
    .expect("build weights from shards");
    assert_eq!(progress_hits, 1);
    assert_eq!(built.docs.len(), 2);

    save_cached_weights(tmp.path(), &built).expect("save GLXW cache");
    let reloaded = load_cached_weights(tmp.path())
        .expect("load GLXW cache")
        .expect("cache should exist");
    assert_eq!(reloaded.docs.len(), 2);

    let engine = build_direct_shard_engine(Some(tmp.path()));
    let stats = engine
        .rebuild_weights_sync(None, false)
        .expect("rebuild direct shard engine");
    assert_eq!(stats.total_docs, 2);
}

#[tokio::test]
async fn micro_http_api_runs_zero_llm_sessions_and_multi_turn_refinement() {
    let store = build_store_service(None).expect("in-memory store");
    // Ensure default seed media asset exists in ledger and refresh weights
    store
        .lookup_kernel()
        .seed_default_asset_if_empty()
        .expect("seed lookup asset");
    store
        .micro_engine()
        .rebuild_weights_from_ledger()
        .expect("build weights from ledger");

    let app = build_router(store);

    // 1. Check weights status
    let status_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/micro/weights/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(status_resp.status(), StatusCode::OK);
    let status_body: Value =
        serde_json::from_slice(&status_resp.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert_eq!(status_body["zero_llm"], true);
    assert!(status_body["stats"]["total_docs"].as_u64().unwrap() >= 1);

    // 2. Run first pseudo-inference turn (creates a HEAV3NS-MICRO session automatically)
    let infer_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/infer")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "prompt": "silver haired anime android woman with red glasses",
                        "limit": 5,
                        "deduplicate": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(infer_resp.status(), StatusCode::OK);
    let infer_json: Value =
        serde_json::from_slice(&infer_resp.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert_eq!(infer_json["zero_llm"], true);
    let session_id = infer_json["session_id"].as_str().unwrap().to_string();
    assert!(infer_json["turn"]["hero"]["image_id"].is_string());
    assert!(!infer_json["turn"]["walkthrough"]
        .as_array()
        .unwrap()
        .is_empty());

    // 3. Follow-up refinement turn in the same session
    let refine_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/infer")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "session_id": session_id,
                        "prompt": "black futuristic armor",
                        "refine_from_session": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(refine_resp.status(), StatusCode::OK);
    let refine_json: Value =
        serde_json::from_slice(&refine_resp.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert_eq!(refine_json["turn"]["refined_with_context"], true);

    // 4. Fetch session history and verify both turns were persisted in HEAV3NS-MICRO
    let sess_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/micro/sessions/{session_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sess_resp.status(), StatusCode::OK);
    let sess_json: Value =
        serde_json::from_slice(&sess_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(sess_json["turns"].as_array().unwrap().len(), 2);

    // 5. Verify /api/micro/styles and /api/micro/moods endpoints
    let styles_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/micro/styles")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(styles_resp.status(), StatusCode::OK);
    let styles_json: Value =
        serde_json::from_slice(&styles_resp.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert!(styles_json["styles"].is_array());

    let moods_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/micro/moods")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(moods_resp.status(), StatusCode::OK);
    let moods_json: Value =
        serde_json::from_slice(&moods_resp.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert!(moods_json["moods"].is_array());
}

#[test]
fn mood_vibe_secondary_filter_invokes_distinct_weighted_shards() {
    let mut builder = WeightIndexBuilder::new(WeightModelConfig::default());

    let cozy_cabin = make_asset(
        "cozy_cabin",
        "https://ideogram.ai/assets/image/balanced/response/cozy_cabin@2k",
        "Warm cozy forest cabin with glowing fireplace candlelight and autumn lantern warmth",
        "Warm cozy forest cabin with glowing fireplace candlelight and autumn lantern warmth",
        Some("hash_cozy"),
    );
    let eerie_cabin = make_asset(
        "eerie_cabin",
        "https://ideogram.ai/assets/image/balanced/response/eerie_cabin@2k",
        "Dark eerie haunted forest cabin in ominous midnight shadows and gothic horror mist",
        "Dark eerie haunted forest cabin in ominous midnight shadows and gothic horror mist",
        Some("hash_eerie"),
    );

    assert!(builder.ingest_record(0, &cozy_cabin));
    assert!(builder.ingest_record(1, &eerie_cabin));
    let index = builder.finalize(2);

    let moods = index.available_moods();
    assert!(moods.iter().any(|m| m.id == "cozy"));
    assert!(moods.iter().any(|m| m.id == "eerie"));

    let cozy_out = index
        .infer(&WeightedQueryParams {
            prompt: "forest cabin".to_string(),
            mood: Some("cozy".to_string()),
            ..Default::default()
        })
        .expect("cozy infer");
    assert_eq!(cozy_out.results[0].image_id, "cozy_cabin");
    assert!(cozy_out.results[0].breakdown.mood_score > 0.0);

    let eerie_out = index
        .infer(&WeightedQueryParams {
            prompt: "forest cabin".to_string(),
            mood: Some("eerie".to_string()),
            ..Default::default()
        })
        .expect("eerie infer");
    assert_eq!(eerie_out.results[0].image_id, "eerie_cabin");
    assert!(eerie_out.results[0].breakdown.mood_score > 0.0);
}

#[test]
fn zenith_mood_classifier_eliminates_false_positives_and_damps_opposites() {
    use dreambees_omega::domain::{detect_query_moods, normalize_prompt};

    // Ambiguous color/hair terms alone must NOT falsely trigger melancholic or eerie
    let neutral = detect_query_moods(&normalize_prompt(
        "girl with dark hair wearing a blue shirt",
    ));
    assert!(
        neutral.is_empty(),
        "expected no false-positive mood tags for neutral clothing/hair, got {neutral:?}"
    );

    // Bigram phrase precision: "blue hour" + "rainy night" -> melancholic
    let rainy = detect_query_moods(&normalize_prompt("blue hour on a rainy night street"));
    assert_eq!(rainy[0].0, "mood:melancholic");

    // Opposition damping: strong joyful/sunny scene with one weak "shadow" suppresses eerie
    let bright = detect_query_moods(&normalize_prompt(
        "sunny bright joyful playful smiling spring garden with soft shadow",
    ));
    assert_eq!(bright[0].0, "mood:euphoric");
    assert!(
        !bright.iter().any(|(m, _)| m == "mood:eerie"),
        "opposition damping should suppress stray eerie cue in bright joyful scene, got {bright:?}"
    );

    // Multilingual mood support (Spanish)
    let spanish_eerie = detect_query_moods(&normalize_prompt("bosque oscuro misterioso y sombra"));
    assert_eq!(spanish_eerie[0].0, "mood:eerie");
}

#[test]
fn zenith_style_classifier_eliminates_generic_noise_and_separates_mediums() {
    use dreambees_omega::domain::{detect_query_styles, normalize_prompt};

    // Generic quality/art buzzwords alone must NOT pollute style buckets
    let generic = detect_query_styles(&normalize_prompt("8k masterpiece detailed digital art"));
    assert!(
        generic.is_empty(),
        "expected no false-positive style tags for generic buzzwords, got {generic:?}"
    );

    // Bigram style precision + opposition damping (photoreal vs anime)
    let photo = detect_query_styles(&normalize_prompt(
        "studio photography portrait shot on 35mm film with 85mm lens",
    ));
    assert_eq!(photo[0].0, "style:photoreal");

    let oil = detect_query_styles(&normalize_prompt(
        "impressionist oil painting on canvas with palette knife brushstrokes",
    ));
    assert_eq!(oil[0].0, "style:painterly");

    // End-to-end style axis steering on identical subject
    let mut builder = WeightIndexBuilder::new(WeightModelConfig::default());
    let anime_cat = make_asset(
        "anime_cat",
        "https://images-ng.pixai.art/gi/orig/anime_cat.jpg",
        "Anime cel shaded illustration of a white cat sitting on a rooftop",
        "Anime cel shaded illustration of a white cat sitting on a rooftop",
        Some("hash_anime_cat"),
    );
    let photo_cat = make_asset(
        "photo_cat",
        "https://ideogram.ai/assets/image/balanced/response/photo_cat@2k",
        "Candid 35mm film studio photography of a white cat sitting on a rooftop",
        "Candid 35mm film studio photography of a white cat sitting on a rooftop",
        Some("hash_photo_cat"),
    );
    assert!(builder.ingest_record(0, &anime_cat));
    assert!(builder.ingest_record(1, &photo_cat));
    let index = builder.finalize(2);

    let anime_res = index
        .infer(&WeightedQueryParams {
            prompt: "white cat on rooftop".to_string(),
            style: Some("anime".to_string()),
            ..Default::default()
        })
        .expect("anime style infer");
    assert_eq!(anime_res.results[0].image_id, "anime_cat");
    assert!(anime_res.results[0].breakdown.style_score > 0.0);

    let photo_res = index
        .infer(&WeightedQueryParams {
            prompt: "white cat on rooftop".to_string(),
            style: Some("photoreal".to_string()),
            ..Default::default()
        })
        .expect("photoreal style infer");
    assert_eq!(photo_res.results[0].image_id, "photo_cat");
    assert!(photo_res.results[0].breakdown.style_score > 0.0);
}

#[test]
fn structured_provenance_negation_guard_and_joint_style_mood_synergy() {
    use dreambees_omega::domain::{detect_query_styles, normalize_prompt};

    // Negation guard: "no anime, studio photography" must NOT tag style:anime
    let negated = detect_query_styles(&normalize_prompt("no anime, candid studio photography"));
    assert_eq!(negated[0].0, "style:photoreal");
    assert!(
        !negated.iter().any(|(s, _)| s == "style:anime"),
        "negation guard should suppress negated anime style, got {negated:?}"
    );

    // Structured checkpoint tag classifies style even when prompt is medium-neutral
    let mut builder = WeightIndexBuilder::new(WeightModelConfig::default());

    let mut tagged_anime_cozy = make_asset(
        "anime_cozy_cafe",
        "https://images-ng.pixai.art/gi/orig/anime_cozy_cafe.jpg",
        "Warm cozy cafe with glowing lantern and hot coffee cup",
        "Warm cozy cafe with glowing lantern and hot coffee cup",
        Some("hash_ac"),
    );
    tagged_anime_cozy.retrieval_tags = vec![
        "model_name::Anima".to_string(),
        "1girl".to_string(),
        "looking_at_viewer".to_string(),
    ];

    let mut photo_cozy_only = make_asset(
        "photo_cozy_cafe",
        "https://ideogram.ai/assets/image/balanced/response/photo_cozy_cafe@2k",
        "Warm cozy cafe with glowing lantern and hot coffee cup, 35mm studio photography",
        "Warm cozy cafe with glowing lantern and hot coffee cup, 35mm studio photography",
        Some("hash_pc"),
    );
    photo_cozy_only.retrieval_tags = vec!["model_name::RealVisXL".to_string()];

    let mut anime_eerie_only = make_asset(
        "anime_eerie_cafe",
        "https://images-ng.pixai.art/gi/orig/anime_eerie_cafe.jpg",
        "Haunted eerie dark cafe with shadows and gothic mist",
        "Haunted eerie dark cafe with shadows and gothic mist",
        Some("hash_ae"),
    );
    anime_eerie_only.retrieval_tags = vec!["model_name::Anima".to_string()];

    assert!(builder.ingest_record(0, &tagged_anime_cozy));
    assert!(builder.ingest_record(1, &photo_cozy_only));
    assert!(builder.ingest_record(2, &anime_eerie_only));
    let index = builder.finalize(3);

    // Joint Style=anime + Mood=cozy must pick anime_cozy_cafe #1 via structured tag + joint synergy!
    let joint = index
        .infer(&WeightedQueryParams {
            prompt: "cafe".to_string(),
            style: Some("anime".to_string()),
            mood: Some("cozy".to_string()),
            ..Default::default()
        })
        .expect("joint style+mood infer");

    assert_eq!(joint.results[0].image_id, "anime_cozy_cafe");
    assert!(joint.results[0].breakdown.style_score > 0.0);
    assert!(joint.results[0].breakdown.mood_score > 0.0);
}

#[test]
fn stemmed_phrases_and_mood_negation_invariants_hold() {
    use dreambees_omega::domain::{detect_query_moods, detect_query_styles, normalize_prompt};

    // Stemmed style bigrams that previously broke under stem_token (-ing/-ed stripping)
    let style_cases = [
        ("cel-shaded character", "style:anime"),
        ("stained glass window", "style:sculpture_craft"),
        ("wood carving ornament", "style:sculpture_craft"),
        ("charcoal drawing portrait", "style:sketch_ink"),
        ("matte painting valley", "style:fantasy"),
        ("ray tracing reflection", "style:3d_render"),
        ("oil painting canvas", "style:painterly"),
    ];
    for (phrase, expected) in style_cases {
        let got = detect_query_styles(&normalize_prompt(phrase));
        assert_eq!(
            got.first().map(|(s, _)| s.as_str()),
            Some(expected),
            "stemmed phrase '{phrase}' should match '{expected}', got {got:?}"
        );
    }

    // Stemmed mood tokens + mood negation guard
    let floating = detect_query_moods(&normalize_prompt("floating island in dreamy sky"));
    assert_eq!(floating[0].0, "mood:dreamy");

    let negated_mood = detect_query_moods(&normalize_prompt("not eerie, warm cozy cabin"));
    assert_eq!(negated_mood[0].0, "mood:cozy");
    assert!(
        !negated_mood.iter().any(|(m, _)| m == "mood:eerie"),
        "mood negation guard should suppress 'not eerie', got {negated_mood:?}"
    );

    // Cold-start exemplar fallback: sparse prompt with explicit style still returns pure style match
    let mut builder = WeightIndexBuilder::new(WeightModelConfig::default());
    let pixel_art = make_asset(
        "pixel_castle",
        "https://cdn3.mage.space/creations/px/image/pixel_castle.jpg",
        "16bit pixel art sprite of a retro gameboy castle",
        "16bit pixel art sprite of a retro gameboy castle",
        Some("hash_px"),
    );
    assert!(builder.ingest_record(0, &pixel_art));
    let index = builder.finalize(1);

    let cold = index
        .infer(&WeightedQueryParams {
            prompt: "unseen_coined_subject_xyz".to_string(),
            style: Some("pixel_retro".to_string()),
            ..Default::default()
        })
        .expect("cold-start style fallback should succeed");
    assert_eq!(cold.results.len(), 1);
    assert_eq!(cold.results[0].image_id, "pixel_castle");
}

#[test]
fn positional_tokenizer_preserves_repeated_bigrams_multi_negation_and_durable_cdn() {
    use dreambees_omega::domain::{detect_query_styles, tokenize_positional};

    // Repeated word before bigram: "an oil lamp in an oil painting" must preserve ("oil", "paint")
    let oil = detect_query_styles(&tokenize_positional("an oil lamp in an oil painting"));
    assert_eq!(oil[0].0, "style:painterly");

    // Multi-clause negation: second "no" must NOT be dropped by deduplication!
    let multi_neg = detect_query_styles(&tokenize_positional(
        "no text, no anime, candid studio photography",
    ));
    assert_eq!(multi_neg[0].0, "style:photoreal");
    assert!(
        !multi_neg.iter().any(|(s, _)| s == "style:anime"),
        "second 'no' must suppress 'anime', got {multi_neg:?}"
    );

    // Blocked Discord CDN URLs are rejected at ingest time; durable CDN assets are indexed
    let mut builder = WeightIndexBuilder::new(WeightModelConfig::default());
    let discord_rec = make_asset(
        "disc_anime",
        "https://cdn.discordapp.com/attachments/123/456/disc_anime.png?ex=abc",
        "Anime manga cel shaded portrait illustration",
        "Anime manga cel shaded portrait illustration",
        Some("hash_disc"),
    );
    let mage_rec = make_asset(
        "mage_anime",
        "https://cdn3.mage.space/creations/abc/image/mage_anime.jpg",
        "Anime manga cel shaded portrait illustration",
        "Anime manga cel shaded portrait illustration",
        Some("hash_mage"),
    );
    assert!(!builder.ingest_record(0, &discord_rec));
    assert!(builder.ingest_record(1, &mage_rec));
    let index = builder.finalize(1);

    assert_eq!(index.docs.len(), 1);
    let styles = index.available_styles();
    let anime_style = styles
        .iter()
        .find(|s| s.id == "anime")
        .expect("anime style present");
    assert!(
        anime_style.preview_url.contains("mage.space"),
        "expected durable mage.space preview, got {}",
        anime_style.preview_url
    );
}

#[tokio::test]
async fn hybrid_sunburst_compose_tracks_prefix_cache_layers_and_pricing() {
    async fn resp_json(resp: axum::response::Response) -> Value {
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    let store = build_store_service(None).expect("in-memory store");
    store
        .lookup_kernel()
        .seed_default_asset_if_empty()
        .expect("seed lookup asset");
    store
        .micro_engine()
        .rebuild_weights_from_ledger()
        .expect("build weights from ledger");

    let app = build_router(store);

    // 1. Model card & exact pricing schedule
    let model_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/micro/hybrid/model")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(model_resp.status(), StatusCode::OK);
    let model_json = resp_json(model_resp).await;
    assert_eq!(model_json["model"], "gpt-image-2.6-sunburst");
    assert_eq!(model_json["pricing"]["image_input_per_million_usd"], 4.0);
    assert_eq!(model_json["pricing"]["image_output_per_million_usd"], 15.0);
    assert_eq!(
        model_json["pricing"]["image_cached_input_per_million_usd"],
        1.0
    );
    assert_eq!(model_json["pricing"]["text_input_per_million_usd"], 2.5);
    assert!(model_json["pricing"]["text_output_per_million_usd"].is_null());
    assert_eq!(
        model_json["pricing"]["text_cached_input_per_million_usd"],
        0.625
    );

    // 2. Turn 1: initial hybrid composition (local_ml mode for deterministic offline test)
    let turn1_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/hybrid/compose")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "prompt": "cyberpunk samurai standing on a neon rooftop",
                        "mode": "local_ml",
                        "aspect_ratio": "16:9",
                        "style": "cyberpunk",
                        "mood": "neon-night"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(turn1_resp.status(), StatusCode::OK);
    let t1 = resp_json(turn1_resp).await;
    let session_id = t1["session_id"].as_str().unwrap().to_string();
    let prefix_hash_1 = t1["turn"]["cost_breakdown"]["cache_prefix_hash"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(t1["turn"]["assistant_reply"]
        .as_str()
        .unwrap()
        .contains("Composed"));
    assert_eq!(t1["turn"]["composition"]["aspect_ratio"], "16:9");
    assert_eq!(t1["turn"]["cost_breakdown"]["text_cached_input_tokens"], 0);

    // 3. Turn 2: incremental follow-up reuses stable prefix -> cached input tokens > 0
    let turn2_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/hybrid/compose")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "session_id": session_id,
                        "prompt": "add falling rain and sharper reflections",
                        "mode": "local_ml",
                        "aspect_ratio": "16:9",
                        "style": "cyberpunk",
                        "mood": "neon-night"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(turn2_resp.status(), StatusCode::OK);
    let t2 = resp_json(turn2_resp).await;
    assert_eq!(
        t2["turn"]["cost_breakdown"]["cache_prefix_hash"]
            .as_str()
            .unwrap(),
        prefix_hash_1
    );
    assert!(
        t2["turn"]["cost_breakdown"]["text_cached_input_tokens"]
            .as_u64()
            .unwrap()
            > 0,
        "follow-up turn should hit cached prefix tokens"
    );

    // 4. Turn 3: explicit interactive layer patch overrides lighting_mood & aspect_ratio
    let turn3_resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/hybrid/compose")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "session_id": session_id,
                        "prompt": "refine composition layers",
                        "mode": "local_ml",
                        "layers": {
                            "lighting_mood": "warm golden hour rim lighting",
                            "aspect_ratio": "9:16"
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(turn3_resp.status(), StatusCode::OK);
    let t3 = resp_json(turn3_resp).await;
    assert_eq!(
        t3["turn"]["composition"]["lighting_mood"],
        "warm golden hour rim lighting"
    );
    assert_eq!(t3["turn"]["composition"]["aspect_ratio"], "9:16");
}

#[tokio::test]
async fn hybrid_sessions_persist_rename_revert_and_enforce_luna_offload_gate() {
    use dreambees_omega::infrastructure::MicroRuntimeBridge;

    async fn resp_json(resp: axum::response::Response) -> Value {
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    // 1. Verify disk-backed session persistence across bridge restart
    let tmp = TempDir::new().expect("tempdir");
    let bridge1 = MicroRuntimeBridge::with_persistence(Some(tmp.path()));
    let created = bridge1.create_session(Some("Neon Samurai Study".to_string()));
    let sid_disk = created.session_id.clone();
    drop(bridge1);

    let bridge2 = MicroRuntimeBridge::with_persistence(Some(tmp.path()));
    let restored = bridge2
        .get_session(&sid_disk)
        .expect("session should survive restart on disk");
    assert_eq!(restored.title, "Neon Samurai Study");

    // 2. Verify HTTP rename, revert, and Luna escalation offload routing
    let store = build_store_service(None).expect("in-memory store");
    store
        .lookup_kernel()
        .seed_default_asset_if_empty()
        .expect("seed lookup asset");
    store
        .micro_engine()
        .rebuild_weights_from_ledger()
        .expect("build weights from ledger");
    let app = build_router(store);

    // Turn 1: repeatable slash command -> offloaded to Traditional ML
    let t1_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/hybrid/compose")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "prompt": "/style watercolor",
                        "mode": "local_ml",
                        "luna_policy": "auto"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(t1_resp.status(), StatusCode::OK);
    let t1 = resp_json(t1_resp).await;
    let session_id = t1["session_id"].as_str().unwrap().to_string();
    let turn1_id = t1["turn"]["turn_id"].as_str().unwrap().to_string();
    assert_eq!(t1["turn"]["llm_escalated"], false);
    assert!(t1["turn"]["escalation_reason"]
        .as_str()
        .unwrap()
        .contains("Offloaded to Traditional ML"));

    // Turn 2: advisory question triggers Luna escalation gate (graceful fallback without API key)
    let t2_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/hybrid/compose")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "session_id": session_id,
                        "prompt": "what lighting and framing would elevate this scene?",
                        "mode": "local_ml",
                        "luna_policy": "auto"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(t2_resp.status(), StatusCode::OK);
    let t2 = resp_json(t2_resp).await;
    assert_eq!(t2["turn"]["creative_intent"], "advisory");
    assert!(t2["turn"]["escalation_reason"]
        .as_str()
        .unwrap()
        .contains("Escalated to gpt-6-luna"));

    // Rename session via PATCH /api/micro/sessions/:id
    let rename_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/micro/sessions/{session_id}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "title": "Watercolor Study" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rename_resp.status(), StatusCode::OK);
    let renamed = resp_json(rename_resp).await;
    assert_eq!(renamed["title"], "Watercolor Study");

    // Revert session back to Turn 1 via POST /api/micro/sessions/:id/revert
    let revert_resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/micro/sessions/{session_id}/revert"))
                .header("content-type", "application/json")
                .body(Body::from(json!({ "turn_id": turn1_id }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(revert_resp.status(), StatusCode::OK);
    let reverted = resp_json(revert_resp).await;
    assert_eq!(reverted["turns"].as_array().unwrap().len(), 1);
    assert_eq!(reverted["turns"][0]["turn_id"], turn1_id);
}
