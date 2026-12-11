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

#[tokio::test]
async fn byok_config_validation_vault_persistence_and_live_verification_endpoint() {
    use axum::{http::HeaderMap, routing::get, Json, Router};

    async fn resp_json(resp: axum::response::Response) -> Value {
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    // 1. Spin up a local mock OpenAI-compatible `/v1/models` server on an ephemeral port.
    let valid_secret = "sk-proj-dreambees-byok-verify-9988";
    let expected_auth = format!("Bearer {valid_secret}");
    let mock_router = Router::new().route(
        "/v1/models",
        get({
            let expected_auth = expected_auth.clone();
            move |headers: HeaderMap| async move {
                let auth = headers
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if auth == expected_auth {
                    (
                        StatusCode::OK,
                        Json(json!({
                            "object": "list",
                            "data": [
                                { "id": "gpt-image-2.6-sunburst" },
                                { "id": "gpt-6-luna" }
                            ]
                        })),
                    )
                } else {
                    (
                        StatusCode::UNAUTHORIZED,
                        Json(json!({
                            "error": { "message": "Incorrect API key provided" }
                        })),
                    )
                }
            }
        }),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock server");
    let addr = listener.local_addr().expect("local addr");
    let mock_handle = tokio::spawn(async move {
        let _ = axum::serve(listener, mock_router).await;
    });
    let mock_base_url = format!("http://{addr}/v1");

    // 2. Boot a disk-backed store so AES-256-GCM BYOK vault persistence is active.
    let tmp = TempDir::new().expect("tempdir");
    let store = build_store_service(Some(tmp.path())).expect("disk store");
    let app = build_router(store);

    // 3. Reject malformed URL and whitespace-containing API keys cleanly with HTTP 400.
    let bad_url_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/hybrid/config")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "base_url": "ftp://invalid" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_url_resp.status(), StatusCode::BAD_REQUEST);

    let bad_key_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/hybrid/config")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "api_key": "sk-bad key with spaces" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_key_resp.status(), StatusCode::BAD_REQUEST);

    // 4. Save valid BYOK config with encrypted vault persistence + custom routing defaults.
    let save_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/hybrid/config")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "provider_id": "custom",
                        "api_key": valid_secret,
                        "persist_key": true,
                        "base_url": mock_base_url,
                        "model": "gpt-image-2.6-sunburst",
                        "luna_model": "gpt-6-luna",
                        "default_mode": "sunburst",
                        "default_luna_policy": "always"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(save_resp.status(), StatusCode::OK);
    let saved = resp_json(save_resp).await;
    assert_eq!(saved["api_key_configured"], true);
    assert_eq!(saved["key_source"], "vault");
    assert_eq!(saved["persisted"], true);
    assert_eq!(saved["persistence_available"], true);
    assert_eq!(saved["key_hint"], "sk-pr••••9988");
    assert_eq!(saved["default_mode"], "sunburst");
    assert_eq!(saved["default_luna_policy"], "always");
    assert!(saved["presets"].as_array().unwrap().len() >= 3);

    // 5. Dry-run verify with a wrong candidate key returns `invalid_key` without mutating saved state.
    let bad_verify_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/hybrid/verify")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "api_key": "sk-proj-wrong-candidate-0000",
                        "base_url": mock_base_url
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_verify_resp.status(), StatusCode::OK);
    let bad_verify = resp_json(bad_verify_resp).await;
    assert_eq!(bad_verify["status"], "invalid_key");
    assert_eq!(bad_verify["http_status"], 401);

    // 6. Verify saved credentials against the mock endpoint -> `verified` + model catalog check.
    let ok_verify_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/hybrid/verify")
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_verify_resp.status(), StatusCode::OK);
    let ok_verify = resp_json(ok_verify_resp).await;
    assert_eq!(ok_verify["status"], "verified");
    assert_eq!(ok_verify["http_status"], 200);
    assert_eq!(ok_verify["models_count"], 2);
    assert_eq!(ok_verify["image_model_found"], true);
    assert_eq!(ok_verify["luna_model_found"], true);

    // Cached verification status should now appear on GET /api/micro/hybrid/model.
    let info_resp = app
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
    let info_json = resp_json(info_resp).await;
    assert_eq!(info_json["verification"]["status"], "verified");
    assert_eq!(info_json["capabilities"]["image_generation_ready"], true);

    drop(app);

    // 7. Reboot StoreService from the same TempDir and verify encrypted vault restores BYOK state.
    let rebooted_store = build_store_service(Some(tmp.path())).expect("rebooted disk store");
    let rebooted_app = build_router(rebooted_store);
    let reboot_info_resp = rebooted_app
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
    assert_eq!(reboot_info_resp.status(), StatusCode::OK);
    let reboot_info = resp_json(reboot_info_resp).await;
    assert_eq!(reboot_info["api_key_configured"], true);
    assert_eq!(reboot_info["key_source"], "vault");
    assert_eq!(reboot_info["key_hint"], "sk-pr••••9988");
    assert_eq!(reboot_info["base_url"], mock_base_url);
    assert_eq!(reboot_info["default_mode"], "sunburst");
    assert_eq!(reboot_info["default_luna_policy"], "always");

    // 8. Clear API key -> resets cleanly to local-only state.
    let clear_resp = rebooted_app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/hybrid/config")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "clear_api_key": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(clear_resp.status(), StatusCode::OK);
    let cleared = resp_json(clear_resp).await;
    assert_eq!(cleared["api_key_configured"], false);
    assert_eq!(cleared["key_source"], "none");
    assert!(cleared["key_hint"].is_null());
    assert_eq!(cleared["default_mode"], "hybrid");
    assert_eq!(cleared["default_luna_policy"], "auto");

    mock_handle.abort();
}

#[tokio::test]
async fn byok_separate_image_and_text_url_schemas_are_isolated_and_persist() {
    use axum::{http::HeaderMap, routing::get, Json, Router};

    async fn resp_json(resp: axum::response::Response) -> Value {
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn spawn_mock_models_server(
        expected_secret: &str,
        model_id: &str,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let expected_auth = format!("Bearer {expected_secret}");
        let model_owned = model_id.to_string();
        let router = Router::new().route(
            "/v1/models",
            get(move |headers: HeaderMap| {
                let expected_auth = expected_auth.clone();
                let model_owned = model_owned.clone();
                async move {
                    let auth = headers
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("");
                    if auth == expected_auth {
                        (
                            StatusCode::OK,
                            Json(json!({ "data": [{ "id": model_owned }] })),
                        )
                    } else {
                        (
                            StatusCode::UNAUTHORIZED,
                            Json(json!({ "error": { "message": "Invalid key" } })),
                        )
                    }
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock server");
        let addr = listener.local_addr().expect("addr");
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        (format!("http://{addr}/v1"), handle)
    }

    let image_secret = "sk-proj-image-only-secret-1111";
    let text_secret = "sk-or-v1-text-only-secret-2222";
    let (img_url, img_handle) =
        spawn_mock_models_server(image_secret, "gpt-image-2.6-sunburst").await;
    let (txt_url, txt_handle) = spawn_mock_models_server(text_secret, "openai/gpt-6-luna").await;

    let tmp = TempDir::new().expect("tempdir");
    let store = build_store_service(Some(tmp.path())).expect("disk store");
    let app = build_router(store);

    // 1. Configure ONLY the image BYOK channel via /api/micro/byok/image/config
    let img_cfg_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/byok/image/config")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "provider_id": "openai",
                        "api_key": image_secret,
                        "persist_key": true,
                        "base_url": img_url,
                        "model": "gpt-image-2.6-sunburst"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(img_cfg_resp.status(), StatusCode::OK);
    let img_cfg = resp_json(img_cfg_resp).await;
    assert_eq!(img_cfg["channel"], "image");
    assert_eq!(img_cfg["api_base_path"], "/api/micro/byok/image");
    assert_eq!(img_cfg["page_route"], "/settings/byok/image");
    assert_eq!(img_cfg["api_key_configured"], true);
    assert_eq!(img_cfg["key_hint"], "sk-pr••••1111");

    // 2. Text BYOK channel must remain completely unaffected and unconfigured
    let txt_before_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/micro/byok/text")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(txt_before_resp.status(), StatusCode::OK);
    let txt_before = resp_json(txt_before_resp).await;
    assert_eq!(txt_before["channel"], "text");
    assert_eq!(txt_before["api_base_path"], "/api/micro/byok/text");
    assert_eq!(txt_before["page_route"], "/settings/byok/text");
    assert_eq!(txt_before["api_key_configured"], false);

    // 3. Configure the text BYOK channel independently via /api/micro/byok/text/config
    let txt_cfg_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/byok/text/config")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "provider_id": "openrouter",
                        "api_key": text_secret,
                        "persist_key": true,
                        "base_url": txt_url,
                        "model": "openai/gpt-6-luna"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(txt_cfg_resp.status(), StatusCode::OK);
    let txt_cfg = resp_json(txt_cfg_resp).await;
    assert_eq!(txt_cfg["api_key_configured"], true);
    assert_eq!(txt_cfg["key_hint"], "sk-or••••2222");
    assert_eq!(txt_cfg["model"], "openai/gpt-6-luna");

    // 4. Independently verify both channels against their own mock servers
    let img_verify_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/byok/image/verify")
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    let img_verify = resp_json(img_verify_resp).await;
    assert_eq!(img_verify["status"], "verified");
    assert_eq!(img_verify["model_found"], true);

    let txt_verify_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/byok/text/verify")
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    let txt_verify = resp_json(txt_verify_resp).await;
    assert_eq!(txt_verify["status"], "verified");
    assert_eq!(txt_verify["model_found"], true);

    // 5. Combined overview reports both channels & distinct URL schemas
    let overview_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/micro/byok")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(overview_resp.status(), StatusCode::OK);
    let overview = resp_json(overview_resp).await;
    assert_eq!(overview["image"]["base_url"], img_url);
    assert_eq!(overview["text"]["base_url"], txt_url);
    assert_eq!(overview["capabilities"]["image_generation_ready"], true);
    assert_eq!(overview["capabilities"]["luna_director_ready"], true);

    drop(app);

    // 6. Reboot from disk and confirm both channels restore independently, then clear ONLY text
    let rebooted = build_router(build_store_service(Some(tmp.path())).expect("rebooted store"));
    let clear_txt_resp = rebooted
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/byok/text/config")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "clear_api_key": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let cleared_txt = resp_json(clear_txt_resp).await;
    assert_eq!(cleared_txt["api_key_configured"], false);

    let img_after_resp = rebooted
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/micro/byok/image")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let img_after = resp_json(img_after_resp).await;
    assert_eq!(img_after["api_key_configured"], true);
    assert_eq!(img_after["key_hint"], "sk-pr••••1111");

    img_handle.abort();
    txt_handle.abort();
}

#[tokio::test]
async fn byok_provider_factory_and_router_dispatch_native_protocols_end_to_end() {
    use axum::{http::HeaderMap, routing::get, Json, Router};

    async fn resp_json(resp: axum::response::Response) -> Value {
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    // 1. Mock Anthropic server validating `x-api-key` + `anthropic-version` headers.
    let anthropic_secret = "sk-ant-api03-test-router-1234";
    let anthropic_router = Router::new().route(
        "/v1/models",
        get(move |headers: HeaderMap| async move {
            let key = headers
                .get("x-api-key")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            let version = headers
                .get("anthropic-version")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if key == anthropic_secret && version == "2023-06-01" {
                (
                    StatusCode::OK,
                    Json(json!({ "data": [{ "id": "claude-sonnet-5-5" }] })),
                )
            } else {
                (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({ "error": { "message": "Missing Anthropic auth headers" } })),
                )
            }
        }),
    );
    let ant_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ant_addr = ant_listener.local_addr().unwrap();
    let ant_handle = tokio::spawn(async move {
        let _ = axum::serve(ant_listener, anthropic_router).await;
    });
    let ant_base_url = format!("http://{ant_addr}/v1");

    // 2. Mock Black Forest Labs (FLUX) server validating `x-key` header.
    let bfl_secret = "bfl_test_flux_secret_5678";
    let bfl_router = Router::new().route(
        "/v1/get_result",
        get(move |headers: HeaderMap| async move {
            let key = headers
                .get("x-key")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if key == bfl_secret {
                (
                    StatusCode::NOT_FOUND,
                    Json(json!({ "status": "Task not found" })),
                )
            } else {
                (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({ "detail": "Invalid x-key" })),
                )
            }
        }),
    );
    let bfl_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let bfl_addr = bfl_listener.local_addr().unwrap();
    let bfl_handle = tokio::spawn(async move {
        let _ = axum::serve(bfl_listener, bfl_router).await;
    });
    let bfl_base_url = format!("http://{bfl_addr}/v1");

    // 3. Mock fal.ai server validating `Authorization: Key <secret>`.
    let fal_secret = "fal_key_id:fal_key_secret";
    let fal_router = Router::new().route(
        "/fal-ai/flux-2-pro",
        get(move |headers: HeaderMap| async move {
            let auth = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if auth == format!("Key {fal_secret}") {
                (
                    StatusCode::METHOD_NOT_ALLOWED,
                    Json(json!({ "detail": "POST required" })),
                )
            } else {
                (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({ "detail": "Invalid fal Key auth" })),
                )
            }
        }),
    );
    let fal_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let fal_addr = fal_listener.local_addr().unwrap();
    let fal_handle = tokio::spawn(async move {
        let _ = axum::serve(fal_listener, fal_router).await;
    });
    let fal_base_url = format!("http://{fal_addr}");

    let store = build_store_service(None).expect("in-memory store");
    let app = build_router(store);

    // 4. Verify provider factory catalog endpoints
    let catalog_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/micro/byok/providers")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(catalog_resp.status(), StatusCode::OK);
    let catalog = resp_json(catalog_resp).await;
    let providers = catalog["providers"].as_array().unwrap();
    assert!(providers.len() >= 10);
    assert!(providers.iter().any(|p| p["id"] == "anthropic"));
    assert!(providers.iter().any(|p| p["id"] == "bfl"));
    assert!(providers.iter().any(|p| p["id"] == "fal"));
    assert!(providers.iter().any(|p| p["id"] == "groq"));
    assert!(providers.iter().any(|p| p["id"] == "xai"));

    // 5. Configure & verify Anthropic on Text BYOK channel
    let ant_cfg_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/byok/text/config")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "provider_id": "anthropic",
                        "api_key": anthropic_secret,
                        "base_url": ant_base_url,
                        "model": "claude-sonnet-5-5"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ant_cfg_resp.status(), StatusCode::OK);
    let ant_cfg = resp_json(ant_cfg_resp).await;
    assert_eq!(ant_cfg["route"]["wire_protocol"], "anthropic_messages");
    assert_eq!(ant_cfg["route"]["auth_scheme"], "anthropic_api_key");

    let ant_verify_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/byok/text/verify")
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    let ant_verify = resp_json(ant_verify_resp).await;
    assert_eq!(ant_verify["status"], "verified");
    assert_eq!(ant_verify["model_found"], true);

    // 6. Configure & verify BFL FLUX (`x-key`) on Image BYOK channel
    let bfl_cfg_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/byok/image/config")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "provider_id": "bfl",
                        "api_key": bfl_secret,
                        "base_url": bfl_base_url,
                        "model": "flux-3.1-image"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bfl_cfg_resp.status(), StatusCode::OK);
    let bfl_cfg = resp_json(bfl_cfg_resp).await;
    assert_eq!(bfl_cfg["route"]["wire_protocol"], "bfl_flux");
    assert_eq!(bfl_cfg["route"]["auth_scheme"], "bfl_x_key");

    let bfl_verify_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/byok/image/verify")
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    let bfl_verify = resp_json(bfl_verify_resp).await;
    assert_eq!(bfl_verify["status"], "verified");

    // 7. Dry-run verify fal.ai (`Authorization: Key ...`) candidate on Image BYOK channel
    let fal_verify_resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/byok/image/verify")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "provider_id": "fal",
                        "api_key": fal_secret,
                        "base_url": fal_base_url,
                        "model": "fal-ai/flux-2-pro"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let fal_verify = resp_json(fal_verify_resp).await;
    assert_eq!(fal_verify["status"], "verified");

    ant_handle.abort();
    bfl_handle.abort();
    fal_handle.abort();
}

#[tokio::test]
async fn byok_round2_native_providers_and_router_circuit_breaker_endpoints() {
    use axum::{http::HeaderMap, routing::get, Json, Router};

    async fn resp_json(resp: axum::response::Response) -> Value {
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    // 1. Mock Replicate `/v1/account` validating Bearer r8_ token
    let rep_secret = "r8_dreambees_replicate_test_001";
    let rep_router = Router::new().route(
        "/v1/account",
        get(move |headers: HeaderMap| async move {
            let auth = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if auth == format!("Bearer {rep_secret}") {
                (
                    StatusCode::OK,
                    Json(json!({ "type": "user", "username": "dreambees_studio" })),
                )
            } else {
                (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({ "detail": "Invalid Replicate token" })),
                )
            }
        }),
    );
    let rep_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rep_addr = rep_listener.local_addr().unwrap();
    let rep_handle = tokio::spawn(async move {
        let _ = axum::serve(rep_listener, rep_router).await;
    });
    let rep_base_url = format!("http://{rep_addr}/v1");

    // 2. Mock Ideogram `/v1/ideogram-v3/generate` validating native `Api-Key` header
    let ideo_secret = "ideo_native_api_key_999";
    let ideo_router = Router::new().route(
        "/v1/ideogram-v3/generate",
        get(move |headers: HeaderMap| async move {
            let key = headers
                .get("api-key")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if key == ideo_secret {
                (
                    StatusCode::METHOD_NOT_ALLOWED,
                    Json(json!({ "message": "Use POST to generate" })),
                )
            } else {
                (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({ "message": "Invalid Api-Key" })),
                )
            }
        }),
    );
    let ideo_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ideo_addr = ideo_listener.local_addr().unwrap();
    let ideo_handle = tokio::spawn(async move {
        let _ = axum::serve(ideo_listener, ideo_router).await;
    });
    let ideo_base_url = format!("http://{ideo_addr}");

    // 3. Mock Stability AI `/v1/user/account` validating Bearer token
    let stab_secret = "sk-stability-test-777";
    let stab_router = Router::new().route(
        "/v1/user/account",
        get(move |headers: HeaderMap| async move {
            let auth = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if auth == format!("Bearer {stab_secret}") {
                (
                    StatusCode::OK,
                    Json(json!({ "id": "user_stab_1", "email": "studio@dreambees.local" })),
                )
            } else {
                (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({ "message": "Invalid Stability key" })),
                )
            }
        }),
    );
    let stab_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let stab_addr = stab_listener.local_addr().unwrap();
    let stab_handle = tokio::spawn(async move {
        let _ = axum::serve(stab_listener, stab_router).await;
    });
    let stab_base_url = format!("http://{stab_addr}");

    // 4. Mock DeepSeek `/v1/models` returning `deepseek-flash`
    let ds_secret = "sk-deepseek-test-4242";
    let ds_router = Router::new().route(
        "/v1/models",
        get(move |headers: HeaderMap| async move {
            let auth = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if auth == format!("Bearer {ds_secret}") {
                (
                    StatusCode::OK,
                    Json(json!({
                        "data": [
                            { "id": "deepseek-flash" },
                            { "id": "deepseek-v4-pro" }
                        ]
                    })),
                )
            } else {
                (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({ "error": { "message": "Invalid DeepSeek key" } })),
                )
            }
        }),
    );
    let ds_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ds_addr = ds_listener.local_addr().unwrap();
    let ds_handle = tokio::spawn(async move {
        let _ = axum::serve(ds_listener, ds_router).await;
    });
    let ds_base_url = format!("http://{ds_addr}/v1");

    let store = build_store_service(None).expect("in-memory store");
    let app = build_router(store);

    // Verify expanded 20-provider catalog
    let catalog_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/micro/byok/providers")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let catalog = resp_json(catalog_resp).await;
    let providers = catalog["providers"].as_array().unwrap();
    assert_eq!(providers.len(), 20);
    for expected in [
        "replicate",
        "ideogram",
        "stability",
        "deepseek",
        "mistral",
        "cohere",
        "cerebras",
        "fireworks",
    ] {
        assert!(
            providers.iter().any(|p| p["id"] == expected),
            "missing registered provider {expected}"
        );
    }

    // Verify Replicate native account probe
    let rep_verify = resp_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/micro/byok/image/verify")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "provider_id": "replicate",
                            "api_key": rep_secret,
                            "base_url": rep_base_url,
                            "model": "black-forest-labs/flux-2-pro"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(rep_verify["status"], "verified");
    assert!(rep_verify["message"]
        .as_str()
        .unwrap()
        .contains("@dreambees_studio"));

    // Verify Ideogram native `Api-Key` probe + route metadata
    let ideo_cfg = resp_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/micro/byok/image/config")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "provider_id": "ideogram",
                            "api_key": ideo_secret,
                            "base_url": ideo_base_url,
                            "model": "ideogram-v3-quality"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(ideo_cfg["route"]["wire_protocol"], "ideogram_v3");
    assert_eq!(ideo_cfg["route"]["auth_scheme"], "ideogram_api_key");
    assert_eq!(ideo_cfg["health"]["circuit_state"], "closed");

    let ideo_verify = resp_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/micro/byok/image/verify")
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(ideo_verify["status"], "verified");

    // Verify Stability AI native `/v1/user/account` probe
    let stab_verify = resp_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/micro/byok/image/verify")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "provider_id": "stability",
                            "api_key": stab_secret,
                            "base_url": stab_base_url,
                            "model": "stable-image-ultra"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(stab_verify["status"], "verified");

    // Verify DeepSeek V4 text provider probe
    let ds_verify = resp_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/micro/byok/text/verify")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "provider_id": "deepseek",
                            "api_key": ds_secret,
                            "base_url": ds_base_url,
                            "model": "deepseek-flash"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(ds_verify["status"], "verified");
    assert_eq!(ds_verify["model_found"], true);

    // Trip circuit breaker on DeepSeek with 3 invalid-key probes and inspect via `/api/micro/byok/router/health`
    for _ in 0..3 {
        let failed = resp_json(
            app.clone()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri("/api/micro/byok/text/verify")
                        .header("content-type", "application/json")
                        .body(Body::from(
                            json!({
                                "provider_id": "deepseek",
                                "api_key": "sk-wrong-deepseek-key",
                                "base_url": ds_base_url,
                                "model": "deepseek-flash"
                            })
                            .to_string(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(failed["status"], "invalid_key");
    }

    let health_before = resp_json(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/micro/byok/router/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let ds_health = health_before["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["provider_id"] == "deepseek")
        .expect("deepseek health entry");
    assert_eq!(ds_health["circuit_state"], "open");
    assert_eq!(ds_health["consecutive_failures"], 3);

    // Reset circuit breaker via POST /api/micro/byok/router/reset
    let health_after = resp_json(
        app.oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/byok/router/reset")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "provider_id": "deepseek" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    let ds_health_reset = health_after["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["provider_id"] == "deepseek")
        .expect("deepseek health entry after reset");
    assert_eq!(ds_health_reset["circuit_state"], "closed");
    assert_eq!(ds_health_reset["consecutive_failures"], 0);

    rep_handle.abort();
    ideo_handle.abort();
    stab_handle.abort();
    ds_handle.abort();
}

#[tokio::test]
async fn byok_model_experience_reviews_validate_aggregate_persist_and_delete() {
    async fn resp_json(resp: axum::response::Response) -> Value {
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    let tmp = TempDir::new().expect("tempdir");
    let store = build_store_service(Some(tmp.path())).expect("disk-backed store");
    let app = build_router(store);

    // 1. Invalid rating (6) and short notes must be rejected with 400
    let bad_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/byok/experiences")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "channel": "image",
                        "provider_id": "ideogram",
                        "model_id": "ideogram-v3-quality",
                        "rating": 6,
                        "headline": "Too high",
                        "experience_notes": "Rating outside 1..=5 should fail validation."
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_resp.status(), StatusCode::BAD_REQUEST);

    // 2. Create two experience reviews for Ideogram v3 Quality (5★ and 4★ -> 4.5★ avg)
    let r1_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/byok/experiences")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "channel": "image",
                        "provider_id": "ideogram",
                        "model_id": "ideogram-v3-quality",
                        "author": "Maya",
                        "rating": 5,
                        "headline": "Sharp poster lettering every time",
                        "experience_notes": "Quoted titles render cleanly on matte paper textures with almost zero spelling errors.",
                        "prompt_tip": "Keep display titles under 6 words in double quotes",
                        "best_for_tags": ["Typography", "Posters"]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r1_resp.status(), StatusCode::CREATED);
    let r1 = resp_json(r1_resp).await;
    let rev1_id = r1["review_id"].as_str().unwrap().to_string();
    assert_eq!(r1["author"], "Maya");

    let r2_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/byok/experiences")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "channel": "image",
                        "provider_id": "ideogram",
                        "model_id": "ideogram-v3-quality",
                        "rating": 4,
                        "headline": "Strong graphic layouts",
                        "experience_notes": "Great Swiss-style grids; slightly slower than Turbo but worth it for finals.",
                        "best_for_tags": ["Typography", "Packaging"]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r2_resp.status(), StatusCode::CREATED);

    // 3. Create one review on Text channel to verify channel filtering
    let r3_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/micro/byok/experiences")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "channel": "text",
                        "provider_id": "anthropic",
                        "model_id": "claude-sonnet-5-5",
                        "rating": 5,
                        "headline": "Best art-direction taste",
                        "experience_notes": "Respects locked layers and suggests concrete camera and lighting upgrades.",
                        "best_for_tags": ["Art Direction"]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r3_resp.status(), StatusCode::CREATED);

    // 4. Query filtered image experiences and verify aggregation math
    let list_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/micro/byok/experiences?channel=image&provider_id=ideogram&model_id=ideogram-v3-quality")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_resp.status(), StatusCode::OK);
    let listed = resp_json(list_resp).await;
    let models = listed["models"].as_array().unwrap();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0]["review_count"], 2);
    assert!((models[0]["average_rating"].as_f64().unwrap() - 4.5).abs() < 1e-5);
    assert_eq!(models[0]["rating_distribution"], json!([0, 0, 0, 1, 1]));
    assert_eq!(models[0]["top_tags"][0]["tag"], "Typography");
    assert_eq!(models[0]["top_tags"][0]["count"], 2);

    // 5. Restart store from same data_dir and verify reviews persisted atomically on disk
    drop(app);
    let store2 = build_store_service(Some(tmp.path())).expect("reopened store");
    let app2 = build_router(store2);

    let after_restart = resp_json(
        app2.clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/micro/byok/experiences")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(after_restart["models"].as_array().unwrap().len(), 2);

    // 6. Delete first review and verify 204 then 404 on repeat delete
    let del_resp = app2
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/micro/byok/experiences/{rev1_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_resp.status(), StatusCode::NO_CONTENT);

    let del_again = app2
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/micro/byok/experiences/{rev1_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_again.status(), StatusCode::NOT_FOUND);
}
