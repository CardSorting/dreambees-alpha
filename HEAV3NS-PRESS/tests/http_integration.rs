// [LAYER: INFRASTRUCTURE]
// Integration Test: HTTP API, Feeds, Sitemaps, and Health Diagnostics Endpoints

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use std::sync::{Arc, Mutex};
use tempfile::tempdir;
use tower::ServiceExt;

use heav3ns_press::core::AutonomousEngine;
use heav3ns_press::domain::policy::{PublishingPolicy, ResourceLimits, RetentionPolicy};
use heav3ns_press::infrastructure::{
    BackupManager, CasStore, FileContentStore, StateReconciler, SysInspector,
};
use heav3ns_press::ui::http::{create_router, create_router_with_token};

const TEST_ADMIN_TOKEN: &str = "test-press-admin-token";

fn build_test_engine(dir: &std::path::Path) -> AutonomousEngine {
    let store = Arc::new(Mutex::new(FileContentStore::new(dir.join("data")).unwrap()));
    let cas = Arc::new(Mutex::new(CasStore::new(dir.join("cas")).unwrap()));
    let backup = Arc::new(Mutex::new(BackupManager::new(dir.join("backups")).unwrap()));
    let reconciler = Arc::new(Mutex::new(
        StateReconciler::new(dir.join("quarantine")).unwrap(),
    ));
    let validator = Arc::new(SysInspector::new(dir));

    let mut engine = AutonomousEngine::new(
        store,
        cas,
        backup,
        validator,
        reconciler,
        PublishingPolicy::default(),
        RetentionPolicy::default(),
        ResourceLimits::default(),
    );
    engine.bootstrap().unwrap();
    engine
}

fn setup_app(dir: &std::path::Path) -> axum::Router {
    create_router_with_token(
        Arc::new(Mutex::new(build_test_engine(dir))),
        TEST_ADMIN_TOKEN,
    )
}

#[tokio::test]
async fn test_http_health_probes() {
    let dir = tempdir().unwrap();
    let app = setup_app(dir.path());

    // Test /healthz
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/healthz")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Test /readyz
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/readyz")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Test /metrics
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/metrics")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let body_str = String::from_utf8(body.to_vec()).unwrap();
    assert!(body_str.contains("heav3ns_uptime_seconds"));
    assert!(body_str.contains("heav3ns_published_items 1"));
}

#[tokio::test]
async fn test_http_public_web_pages_and_feeds() {
    let dir = tempdir().unwrap();
    let app = setup_app(dir.path());

    // Test homepage GET /
    let res = app
        .clone()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("HEAV3NS-PRESS"));
    assert!(html.contains("Welcome to HEAV3NS-PRESS"));

    // Test single article GET /posts/welcome
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/posts/welcome")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("Welcome to HEAV3NS-PRESS"));
    assert!(html.contains("RUST-NATIVE. AUTONOMOUS. DEPLOY-AND-ABANDON."));

    // Test Atom feed GET /feed.xml
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/feed.xml")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let xml = String::from_utf8(body.to_vec()).unwrap();
    assert!(xml.contains("<feed xmlns=\"http://www.w3.org/2005/Atom\">"));
    assert!(xml.contains("<title>Welcome to HEAV3NS-PRESS</title>"));

    // Test Sitemap GET /sitemap.xml
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/sitemap.xml")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let sitemap = String::from_utf8(body.to_vec()).unwrap();
    assert!(sitemap.contains("<loc>/posts/welcome</loc>"));
}

#[tokio::test]
async fn test_http_api_crud_and_autonomous_triggers() {
    let dir = tempdir().unwrap();
    let app = setup_app(dir.path());

    // Create post via API POST /api/posts
    let payload = serde_json::json!({
        "slug": "api-post",
        "title": "API Created Post",
        "body": "This post was created via HTTP API.",
        "author": "ApiUser",
        "publish": true
    });

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/posts")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .header("Content-Type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    // Retrieve via API GET /api/posts/api-post
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/posts/api-post")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Trigger self-healing via API POST /api/heal
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/heal")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Trigger backup via API POST /api/backup
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/backup")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["status"], "created_and_verified");

    // List backups via API GET /api/backup
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/backup")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let bkp_list: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert!(!bkp_list.is_empty());
    assert_eq!(bkp_list[0]["verified"], true);

    // Update post via API PUT /api/posts/api-post
    let update_payload = serde_json::json!({
        "title": "API Created Post (Updated)",
        "body": "Updated body text via PUT.",
        "author": "UpdatedAuthor"
    });
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/posts/api-post")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .header("Content-Type", "application/json")
                .body(Body::from(update_payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let updated_item: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(updated_item["title"], "API Created Post (Updated)");
    assert_eq!(updated_item["version"], 2);

    // Delete post via API DELETE /api/posts/api-post
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri("/api/posts/api-post")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    // Verify deleted post is now 404
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/posts/api-post")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_http_agent_and_revisions_endpoints() {
    let dir = tempdir().unwrap();
    let app = setup_app(dir.path());

    // 1. Test /llms.txt
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/llms.txt")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8(body.to_vec()).unwrap();
    assert!(text.contains("# HEAV3NS-PRESS"));
    assert!(text.contains("Autonomous Supervisor"));

    // 2. Test /.well-known/agent.json
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/.well-known/agent.json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let manifest: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(manifest["name"], "heav3ns-press");
    assert!(manifest["endpoints"].is_array());

    // 3. Test /robots.txt
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/robots.txt")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let robots = String::from_utf8(body.to_vec()).unwrap();
    assert!(robots.contains("Sitemap: /sitemap.xml"));
    assert!(robots.contains("LLMs-Txt: /llms.txt"));

    // 4. Test /rss.xml
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/rss.xml")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let rss = String::from_utf8(body.to_vec()).unwrap();
    assert!(rss.contains("<rss version=\"2.0\""));

    // 5. Test /api/status
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let status_json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(status_json["status"], "green");

    // 6. Test revisions and rollback flow
    // Create an item:
    let payload = serde_json::json!({
        "slug": "rollback-test",
        "title": "Version One Title",
        "body": "Version One Body Content.",
        "author": "Architect",
        "publish": true
    });
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/posts")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .header("Content-Type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    // Update to version 2:
    let update_payload = serde_json::json!({
        "title": "Version Two Title",
        "body": "Version Two Body Content.",
        "author": "Architect"
    });
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/posts/rollback-test")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .header("Content-Type", "application/json")
                .body(Body::from(update_payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Query revisions:
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/posts/rollback-test/revisions")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let revs: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(revs.len(), 2);

    // Rollback to version 1:
    let rollback_payload = serde_json::json!({
        "version": 1
    });
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/posts/rollback-test/rollback")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .header("Content-Type", "application/json")
                .body(Body::from(rollback_payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let rolled_back: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(rolled_back["version"], 3);
    assert_eq!(rolled_back["title"], "Version One Title");
    assert_eq!(rolled_back["body"], "Version One Body Content.");
}

#[tokio::test]
async fn test_http_cache_and_queue_endpoints() {
    let dir = tempdir().unwrap();
    let app = setup_app(dir.path());

    // 1. GET /api/cache/stats
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/cache/stats")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let stats: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(stats["hit_ratio"].is_number());

    // 2. POST /api/cache/clear
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/cache/clear")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 3. POST /api/queue/enqueue
    let enqueue_payload = serde_json::json!({
        "queue": "syndication",
        "payload": { "action": "generate_rss" },
        "priority": 5,
        "idempotency_key": "idemp-http-1"
    });
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/queue/enqueue")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .header("Content-Type", "application/json")
                .body(Body::from(enqueue_payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let enq_res: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(enq_res["job_id"].is_string());

    // 4. GET /api/queue/stats
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/queue/stats")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let q_stats: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(q_stats["waiting"], 1);

    // 5. GET /api/queue/jobs
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/queue/jobs")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let jobs: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0]["queue_name"], "syndication");

    // 6. JoyRide Markdown Render Caching on GET /posts/welcome
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/posts/welcome")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    // Second hit must serve from JoyRide execution cache
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/posts/welcome")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/cache/stats")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let cache_st: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(
        cache_st["hits"].as_u64().unwrap() >= 1,
        "Second read of post must be a JoyRide cache hit"
    );

    // 7. POST /api/queue/pause and POST /api/queue/resume
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/queue/pause")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .header("Content-Type", "application/json")
                .body(Body::from(
                    serde_json::json!({"queue": "syndication"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/queue/resume")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .header("Content-Type", "application/json")
                .body(Body::from(
                    serde_json::json!({"queue": "syndication"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 8. GET /dashboard HTML Observability Console
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/dashboard")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let dash_html = String::from_utf8(body.to_vec()).unwrap();
    assert!(dash_html.contains("Autonomous Operations &amp; Substrates"));
    assert!(dash_html.contains("JoyRide High-Throughput Execution Cache"));
    assert!(dash_html.contains("BroccoliQueue Embedded Background Processor"));

    // 9. POST /api/cache/invalidate
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/cache/invalidate")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .header("Content-Type", "application/json")
                .body(Body::from(
                    serde_json::json!({"prefix": "joyride:hot:"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 10. POST /api/queue/retry-all and POST /api/queue/drain
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/queue/retry-all")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .header("Content-Type", "application/json")
                .body(Body::from(
                    serde_json::json!({"queue": "syndication"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 11. POST /api/queue/promote-delayed
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/queue/promote-delayed")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .header("Content-Type", "application/json")
                .body(Body::from(
                    serde_json::json!({"queue": "syndication"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 12. POST /api/queue/clear-failed
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/queue/clear-failed")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .header("Content-Type", "application/json")
                .body(Body::from(
                    serde_json::json!({"queue": "syndication"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/queue/drain")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .header("Content-Type", "application/json")
                .body(Body::from(
                    serde_json::json!({"queue": "syndication"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_cycle3_press_security_and_resilience() {
    use heav3ns_press::plumbing::markdown::markdown_to_html;

    let dir = tempdir().unwrap();
    // 1. Default create_router (without HEAV3NS_PRESS_ADMIN_TOKEN) fails closed on admin routes
    let fail_closed_app = create_router(Arc::new(Mutex::new(build_test_engine(dir.path()))));
    let res_unauth = fail_closed_app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/heal")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_unauth.status(), StatusCode::UNAUTHORIZED);

    // Public root still succeeds with hardened CSP & frame/mime headers
    let res_pub = fail_closed_app
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res_pub.status(), StatusCode::OK);
    assert_eq!(res_pub.headers()["x-frame-options"], "DENY");
    assert_eq!(res_pub.headers()["x-content-type-options"], "nosniff");
    assert!(res_pub.headers()["content-security-policy"]
        .to_str()
        .unwrap()
        .contains("script-src 'none'"));

    // 2. Cross-site mutation & form-urlencoded queue payloads rejected
    let authed_app = setup_app(dir.path());
    let res_csrf = authed_app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/heal")
                .header("Authorization", format!("Bearer {TEST_ADMIN_TOKEN}"))
                .header("Origin", "https://evil.test")
                .header("Host", "press.local")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_csrf.status(), StatusCode::FORBIDDEN);

    let res_form = authed_app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/queue/retry-all")
                .header("Authorization", format!("bearer {TEST_ADMIN_TOKEN}"))
                .header("Content-Type", "application/x-www-form-urlencoded")
                .body(Body::from("queue=syndication"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_form.status(), StatusCode::BAD_REQUEST);

    // 3. Protocol-relative //evil.example neutralized + O(N) unmatched delimiters fast
    let rendered = markdown_to_html("[click](//evil.example)");
    assert!(rendered.contains("href=\"#\""));
    let t0 = std::time::Instant::now();
    let bomb = "[`*".repeat(8000);
    let _ = markdown_to_html(&bomb);
    assert!(
        t0.elapsed() < std::time::Duration::from_millis(250),
        "unmatched delimiters must scale linearly"
    );

    // 4. Frontmatter scalar sanitization strips injected YAML document separators
    let eng = build_test_engine(dir.path());
    eng.content_service()
        .create_draft("fm-test", "Bad\n---\nstatus: published", "body", "a\nb")
        .unwrap();
    let export_dir = dir.path().join("export");
    eng.preservation()
        .export_to_portable_directory(&export_dir)
        .unwrap();
    let exported = std::fs::read_to_string(export_dir.join("fm-test.md")).unwrap();
    assert!(!exported.contains("\nstatus: published\n"));
}

#[tokio::test]
async fn test_zenith_cycle4_future_published_filtering_and_verified_backup_retention() {
    use heav3ns_press::domain::content::{ContentItem, ContentStatus};
    use heav3ns_press::domain::interfaces::{
        BackupManifest, IBackupManager, IContentStore, ItemFilter,
    };
    use heav3ns_press::infrastructure::backup_manager::BackupManager;
    use heav3ns_press::infrastructure::file_store::FileContentStore;

    let dir = tempdir().unwrap();

    // 1. Future-dated Published items must be filtered out of list_items/list_public/feeds
    let mut store = FileContentStore::new(dir.path().join("content")).unwrap();
    let mut future_item =
        ContentItem::new("future-post", "Future Post", "Hidden body", "Author").unwrap();
    future_item.status = ContentStatus::Published(chrono::Utc::now() + chrono::Duration::days(7));
    store.save_item(&future_item).unwrap();

    let mut past_item = ContentItem::new("past-post", "Past Post", "Live body", "Author").unwrap();
    past_item.status = ContentStatus::Published(chrono::Utc::now() - chrono::Duration::minutes(5));
    store.save_item(&past_item).unwrap();

    let public_list = store
        .list_items(Some(&ItemFilter {
            status: Some(ContentStatus::Published(chrono::Utc::now())),
            ..Default::default()
        }))
        .unwrap();
    assert_eq!(public_list.len(), 1);
    assert_eq!(public_list[0].slug, "past-post");

    // 2. prune_backups must retain at least one verified backup even when newer backups are corrupted
    let mut mgr = BackupManager::new(dir.path().join("backups")).unwrap();
    let manifest_good = BackupManifest::new(1, 0, 0, &[], Vec::new());
    let good_id = mgr
        .create_backup(&manifest_good, &[past_item], &[])
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(15));
    let manifest_bad = BackupManifest::new(1, 0, 0, &[], Vec::new());
    let bad_id = mgr
        .create_backup(&manifest_bad, &[future_item.clone()], &[])
        .unwrap();
    std::fs::write(
        dir.path().join("backups").join(&bad_id).join("items.json"),
        b"corrupt{",
    )
    .unwrap();

    let _pruned = mgr.prune_backups(1).unwrap();
    let remaining = mgr.list_backups().unwrap();
    assert!(
        remaining
            .iter()
            .any(|b| b.backup_id == good_id && b.verified),
        "must preserve verified backup {good_id}, remaining={remaining:?}"
    );
}
