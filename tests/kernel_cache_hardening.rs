// [LAYER: UI]
//! Adversarial regression suite verifying Harness-Evolution v1.1.0 kernel & multi-tier cache
//! hardening across `R2ObjectStore`, `StoreService`, `AlphaCapabilityAdapter`, and Axum HTTP API.

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use tempfile::TempDir;
use tower::ServiceExt;

use dreambees_omega::api::build_router;
use dreambees_omega::core::StoreService;
use dreambees_omega::domain::{LoginRequest, RegisterRequest};
use dreambees_omega::infrastructure::PressBridge;
use dreambees_omega::ledger::D1Ledger;
use dreambees_omega::storage::R2ObjectStore;

#[tokio::test]
async fn http_api_emits_server_timing_x_cache_and_content_verified_etag_304() {
    let ledger = D1Ledger::new();
    let r2 = R2ObjectStore::new();
    let press = PressBridge::new(r2.clone());
    let store = StoreService::new(ledger, r2, press);
    store.seed_defaults_if_empty().expect("seed defaults");
    let app = build_router(store);

    // 1. Cold GET /api/store -> 200 OK, X-Cache: MISS, Server-Timing, content-verified ETag.
    let resp1 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/store")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("cold /api/store");
    assert_eq!(resp1.status(), StatusCode::OK);
    assert_eq!(
        resp1.headers().get("x-cache").and_then(|v| v.to_str().ok()),
        Some("MISS")
    );
    let timing1 = resp1
        .headers()
        .get("server-timing")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        timing1.contains("lane_wait;dur=") && timing1.contains("handler;dur="),
        "expected Server-Timing with lane_wait + handler, got: {timing1}"
    );
    let etag = resp1
        .headers()
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .expect("ETag present")
        .to_string();
    assert!(
        etag.starts_with("W/\"store-e"),
        "unexpected ETag format: {etag}"
    );

    // 2. Warm GET /api/store -> 200 OK with X-Cache: HIT.
    let resp2 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/store")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("warm /api/store");
    assert_eq!(resp2.status(), StatusCode::OK);
    assert_eq!(
        resp2.headers().get("x-cache").and_then(|v| v.to_str().ok()),
        Some("HIT")
    );
    assert_eq!(
        resp2
            .headers()
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok()),
        Some(etag.as_str())
    );

    // 3. Conditional GET with If-None-Match -> 304 Not Modified with X-Cache: HIT + Server-Timing.
    let resp3 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/store")
                .header(header::IF_NONE_MATCH, etag.as_str())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("304 /api/store");
    assert_eq!(resp3.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(
        resp3.headers().get("x-cache").and_then(|v| v.to_str().ok()),
        Some("HIT")
    );
    assert!(resp3.headers().contains_key("server-timing"));
}

#[test]
fn disk_backed_r2_cache_promotes_hot_objects_and_avoids_tombstone_leaks() {
    let dir = TempDir::new().expect("temp dir");
    // Cap RAM cache at 250 bytes: fits 2 x 100-byte objects, evicts 3rd.
    let r2 = R2ObjectStore::open_with_cache_limit(dir.path(), 250).expect("open r2");
    r2.put_bytes("obj/a.bin", &[1u8; 100]).expect("put a");
    r2.put_bytes("obj/b.bin", &[2u8; 100]).expect("put b");
    assert_eq!(r2.cached_bytes(), 200);

    // Promote obj/a.bin to MRU via get_bytes().
    let a = r2.get_bytes("obj/a.bin").expect("get a").expect("present");
    assert_eq!(a.len(), 100);

    // Writing obj/c.bin must evict LRU (obj/b.bin) while keeping RAM <= 250 bytes.
    r2.put_bytes("obj/c.bin", &[3u8; 100]).expect("put c");
    assert_eq!(r2.cached_bytes(), 200);
    assert_eq!(r2.disk_cache_evictions(), 1);

    // Repeated overwrites of the same key stay bounded and never fail.
    for i in 0..64u8 {
        r2.put_bytes("obj/a.bin", &[i; 100]).expect("overwrite a");
    }
    assert_eq!(r2.cached_bytes(), 200);
    assert_eq!(
        r2.get_bytes("obj/a.bin").expect("read a").expect("present")[0],
        63
    );
}

#[test]
fn login_lockout_survives_email_key_spray_beyond_10k_cap() {
    let ledger = D1Ledger::new();
    let r2 = R2ObjectStore::new();
    let press = PressBridge::new(r2.clone());
    let store = StoreService::new(ledger, r2, press);

    store
        .register_user(
            RegisterRequest {
                email: "victim@example.com".to_string(),
                name: "Victim".to_string(),
                password: "correct-password-123".to_string(),
            },
            None,
        )
        .expect("register victim");

    // Lock out victim via 5 failed logins (triggers MAX_LOGIN_FAILURES).
    for _ in 0..5 {
        let _ = store.login_user(
            LoginRequest {
                email: "victim@example.com".to_string(),
                password: "wrong-password".to_string(),
            },
            None,
        );
    }
    let locked = store
        .login_user(
            LoginRequest {
                email: "victim@example.com".to_string(),
                password: "correct-password-123".to_string(),
            },
            None,
        )
        .expect_err("victim must be locked out");
    assert!(locked.to_string().contains("too many failed login"));

    // Spray 10,020 unknown emails (no Argon2id cost since users do not exist) to exceed 10k cap.
    for i in 0..10_020usize {
        let _ = store.login_user(
            LoginRequest {
                email: format!("spray-{i}@attacker.invalid"),
                password: "bad".to_string(),
            },
            None,
        );
    }

    // Victim's active lockout must remain intact (never wiped by failures.clear()).
    let still_locked = store
        .login_user(
            LoginRequest {
                email: "victim@example.com".to_string(),
                password: "correct-password-123".to_string(),
            },
            None,
        )
        .expect_err("victim lockout must survive 10k email key spray");
    assert!(still_locked.to_string().contains("too many failed login"));
}
