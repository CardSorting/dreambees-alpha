// [LAYER: UI]
// @sovereign-ignore SPI-203
//! High-Performance Native HTTP Web Server and Autonomous Endpoints.
//! Exposes public publishing views, Atom/RSS feeds, sitemaps, LLM index,
//! Model Context Protocol metadata, and zero-dependency health/metrics probes.

use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as AxPath, Query, Request, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::core::AutonomousEngine;
use crate::domain::health::HealthState;
use crate::domain::joyride::{CacheKeyBuilder, JoyRideKind};
use crate::plumbing::time::{format_iso8601, now_utc};
use crate::ui::views::{
    render_agent_manifest, render_atom_feed, render_dashboard_page, render_index_page,
    render_llms_txt, render_post_page, render_prometheus_metrics, render_rss_feed,
    render_search_page, render_sitemap,
};

#[derive(Clone)]
pub struct AppState {
    pub engine: Arc<Mutex<AutonomousEngine>>,
    pub admin_token: Option<String>,
    pub allow_insecure_no_auth: bool,
}

fn build_press_router(state: AppState) -> Router {
    Router::new()
        .route("/", get(handle_index))
        .route("/posts/:slug", get(handle_post))
        .route("/search", get(handle_search))
        .route("/feed.xml", get(handle_feed))
        .route("/feed.atom", get(handle_feed))
        .route("/feed.rss", get(handle_rss))
        .route("/rss.xml", get(handle_rss))
        .route("/sitemap.xml", get(handle_sitemap))
        .route("/robots.txt", get(handle_robots_txt))
        .route("/llms.txt", get(handle_llms_txt))
        .route("/.well-known/agent.json", get(handle_agent_manifest))
        .route("/dashboard", get(handle_dashboard))
        .route("/healthz", get(handle_healthz))
        .route("/readyz", get(handle_readyz))
        .route("/metrics", get(handle_metrics))
        .route("/diagnostics", get(handle_diagnostics))
        .route("/api/status", get(handle_api_status))
        .route(
            "/api/posts",
            get(handle_api_list_posts).post(handle_api_create_post),
        )
        .route(
            "/api/posts/:slug",
            get(handle_api_get_post)
                .put(handle_api_update_post)
                .delete(handle_api_delete_post),
        )
        .route("/api/posts/:slug/revisions", get(handle_api_get_revisions))
        .route("/api/posts/:slug/rollback", post(handle_api_rollback))
        .route("/api/heal", post(handle_api_heal))
        .route(
            "/api/backup",
            get(handle_api_list_backups).post(handle_api_backup),
        )
        .route("/api/quarantine", get(handle_api_list_quarantine))
        .route("/api/cache/stats", get(handle_api_cache_stats))
        .route("/api/cache/clear", post(handle_api_cache_clear))
        .route("/api/cache/explain", get(handle_api_cache_explain))
        .route("/api/cache/invalidate", post(handle_api_cache_invalidate))
        .route("/api/queue/stats", get(handle_api_queue_stats))
        .route("/api/queue/jobs", get(handle_api_queue_jobs))
        .route("/api/queue/enqueue", post(handle_api_queue_enqueue))
        .route("/api/queue/retry", post(handle_api_queue_retry))
        .route("/api/queue/retry-all", post(handle_api_queue_retry_all))
        .route(
            "/api/queue/clear-failed",
            post(handle_api_queue_clear_failed),
        )
        .route(
            "/api/queue/promote-delayed",
            post(handle_api_queue_promote_delayed),
        )
        .route("/api/queue/drain", post(handle_api_queue_drain))
        .route("/api/queue/progress", post(handle_api_queue_progress))
        .route("/api/queue/pause", post(handle_api_queue_pause))
        .route("/api/queue/resume", post(handle_api_queue_resume))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            press_admin_auth_middleware,
        ))
        .layer(middleware::from_fn(press_robots_tag_middleware))
        .layer(DefaultBodyLimit::max(4 * 1024 * 1024))
        .with_state(state)
}

async fn press_robots_tag_middleware(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let mut resp = next.run(req).await;
    if !resp.headers().contains_key("X-Robots-Tag") {
        let tag = if path.starts_with("/api/")
            || matches!(
                path.as_str(),
                "/dashboard"
                    | "/diagnostics"
                    | "/metrics"
                    | "/healthz"
                    | "/readyz"
                    | "/.well-known/agent.json"
            )
            || matches!(
                resp.status(),
                StatusCode::NOT_FOUND | StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
            ) {
            Some("noindex, nofollow")
        } else if path == "/search" {
            Some("noindex, follow")
        } else {
            None
        };
        if let Some(val) = tag {
            if let Ok(hv) = axum::http::HeaderValue::from_str(val) {
                resp.headers_mut().insert("X-Robots-Tag", hv);
            }
        }
    }
    resp
}

pub fn create_router(engine: Arc<Mutex<AutonomousEngine>>) -> Router {
    let admin_token = std::env::var("HEAV3NS_PRESS_ADMIN_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let allow_insecure_no_auth = std::env::var("HEAV3NS_PRESS_ALLOW_INSECURE_NO_AUTH")
        .map(|v| matches!(v.trim(), "1" | "true" | "TRUE"))
        .unwrap_or(false);
    build_press_router(AppState {
        engine,
        admin_token,
        allow_insecure_no_auth,
    })
}

pub fn create_router_with_token(
    engine: Arc<Mutex<AutonomousEngine>>,
    admin_token: impl Into<String>,
) -> Router {
    let tok = admin_token.into().trim().to_string();
    build_press_router(AppState {
        engine,
        admin_token: if tok.is_empty() { None } else { Some(tok) },
        allow_insecure_no_auth: false,
    })
}

fn constant_time_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn extract_bearer_ci(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if trimmed.len() > 7 && trimmed[..7].eq_ignore_ascii_case("bearer ") {
        Some(trimmed[7..].trim())
    } else {
        None
    }
}

fn check_same_origin_mutation(req: &Request) -> Result<(), (StatusCode, String)> {
    if matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS) {
        return Ok(());
    }
    if let Some(sec_fetch) = req
        .headers()
        .get("sec-fetch-site")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
    {
        if sec_fetch.eq_ignore_ascii_case("cross-site")
            || sec_fetch.eq_ignore_ascii_case("same-site")
        {
            return Err((
                StatusCode::FORBIDDEN,
                "Cross-site browser mutation rejected".to_string(),
            ));
        }
    }
    if let Some(origin) = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
    {
        let origin_host = origin
            .strip_prefix("https://")
            .or_else(|| origin.strip_prefix("http://"))
            .unwrap_or("");
        let req_host = req
            .headers()
            .get(header::HOST)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .unwrap_or("");
        if origin_host.is_empty()
            || origin_host.contains('/')
            || req_host.is_empty()
            || !origin_host.eq_ignore_ascii_case(req_host)
        {
            return Err((
                StatusCode::FORBIDDEN,
                "Origin mismatch on admin mutation".to_string(),
            ));
        }
    }
    Ok(())
}

fn is_public_press_path(path: &str) -> bool {
    matches!(
        path,
        "/" | "/search"
            | "/feed.xml"
            | "/feed.atom"
            | "/feed.rss"
            | "/rss.xml"
            | "/sitemap.xml"
            | "/robots.txt"
            | "/llms.txt"
            | "/.well-known/agent.json"
            | "/healthz"
            | "/readyz"
            | "/metrics"
            | "/api/status"
    ) || path.starts_with("/posts/")
}

async fn press_admin_auth_middleware(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, (StatusCode, String)> {
    if is_public_press_path(req.uri().path()) {
        return Ok(next.run(req).await);
    }

    check_same_origin_mutation(&req)?;

    let env_token = std::env::var("HEAV3NS_PRESS_ADMIN_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let expected = match state.admin_token.clone().or(env_token) {
        Some(val) => val,
        None if state.allow_insecure_no_auth => return Ok(next.run(req).await),
        None => {
            return Err((
                StatusCode::UNAUTHORIZED,
                "Unauthorized: HEAV3NS_PRESS_ADMIN_TOKEN required (fail-closed)".to_string(),
            ));
        }
    };

    let provided = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(extract_bearer_ci)
        .or_else(|| {
            req.headers()
                .get("x-press-token")
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
        });

    if let Some(token) = provided {
        if constant_time_eq_bytes(token.as_bytes(), expected.as_bytes()) {
            return Ok(next.run(req).await);
        }
    }

    Err((
        StatusCode::UNAUTHORIZED,
        "Unauthorized: valid HEAV3NS_PRESS_ADMIN_TOKEN required".to_string(),
    ))
}

fn html_response(body: String) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header("X-Content-Type-Options", "nosniff")
        .header("X-Frame-Options", "DENY")
        .header(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'self'; style-src 'self' 'unsafe-inline'; script-src 'none'; frame-ancestors 'none'; object-src 'none'; base-uri 'self'",
        )
        .body(body.into())
        .unwrap()
}

// ----------------------------------------------------------------------------
// Public Web Handlers
// ----------------------------------------------------------------------------

async fn handle_index(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let content_svc = engine.content_service();
    let posts = content_svc
        .list_public(50, 0)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;

    if let Some(accept) = headers.get(header::ACCEPT) {
        if let Ok(accept_str) = accept.to_str() {
            if accept_str.contains("application/json") {
                return Ok(Json(posts).into_response());
            }
        }
    }

    let full_page = {
        let cache_arc = engine.cache();
        let mut c = cache_arc
            .lock()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let current_gen = c.stats().current_generation;
        let cache_key = CacheKeyBuilder::index_key(current_gen);
        if let Some(cached) = c.get(&cache_key) {
            cached
        } else {
            let rendered = render_index_page(&posts);
            let _ = c.put(
                &cache_key,
                JoyRideKind::WorkspaceIndex,
                rendered.clone(),
                Some(3600),
                Some("html-index"),
                None,
            );
            rendered
        }
    };

    Ok(html_response(full_page))
}

async fn handle_post(
    AxPath(slug): AxPath<String>,
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, (StatusCode, String)> {
    let (post, cache_arc) = {
        let engine = state
            .engine
            .lock()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let post = engine
            .content_service()
            .get_by_slug(&slug)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?
            .ok_or_else(|| (StatusCode::NOT_FOUND, "Article not found".to_string()))?;
        (post, engine.cache())
    };

    if !post.is_publicly_visible() {
        return Err((StatusCode::NOT_FOUND, "Article not found".to_string()));
    }

    if let Some(accept) = headers.get(header::ACCEPT) {
        if let Ok(accept_str) = accept.to_str() {
            if accept_str.contains("application/json") {
                return Ok(Json(post).into_response());
            }
        }
    }

    let cache_key = CacheKeyBuilder::render_key(&post.sha256_hash);
    let cached_hit = {
        let mut c = cache_arc
            .lock()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        c.get(&cache_key)
    };
    let full_page = if let Some(cached) = cached_hit {
        cached
    } else {
        let rendered = render_post_page(&post);
        if let Ok(mut c) = cache_arc.lock() {
            let _ = c.put_with_tags(
                &cache_key,
                JoyRideKind::HotExecution,
                rendered.clone(),
                Some(300),
                Some("html-render"),
                None,
                vec!["render".to_string(), format!("post:{}", post.slug)],
            );
        }
        rendered
    };

    Ok(html_response(full_page))
}

#[derive(Deserialize)]
struct SearchQuery {
    q: Option<String>,
}

async fn handle_search(
    Query(query): Query<SearchQuery>,
    State(state): State<AppState>,
) -> Result<Response, (StatusCode, String)> {
    let q = query.q.unwrap_or_default();
    let results = {
        let engine = state
            .engine
            .lock()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        engine
            .content_service()
            .search(&q, 20)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?
    };

    // Render public search queries directly outside engine lock without TaskLocal cache pollution
    let full_page = render_search_page(&q, &results);
    Ok(html_response(full_page))
}

async fn handle_feed(State(state): State<AppState>) -> Result<Response, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let content_svc = engine.content_service();
    let posts = content_svc
        .list_public(20, 0)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let now_str = format_iso8601(&now_utc());
    let atom = {
        let cache_arc = engine.cache();
        let mut c = cache_arc
            .lock()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let gen = c.stats().current_generation;
        let cache_key = CacheKeyBuilder::feed_key("atom", gen);
        if let Some(cached) = c.get(&cache_key) {
            cached
        } else {
            let rendered = render_atom_feed(&posts, &now_str);
            let _ = c.put(
                &cache_key,
                JoyRideKind::WorkspaceIndex,
                rendered.clone(),
                Some(3600),
                Some("feed"),
                None,
            );
            rendered
        }
    };

    Ok(text_response("application/atom+xml; charset=utf-8", atom))
}

async fn handle_rss(State(state): State<AppState>) -> Result<Response, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let posts = engine
        .content_service()
        .list_public(20, 0)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let now_str = format_iso8601(&now_utc());
    let rss = {
        let cache_arc = engine.cache();
        let mut c = cache_arc
            .lock()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let gen = c.stats().current_generation;
        let cache_key = CacheKeyBuilder::feed_key("rss", gen);
        if let Some(cached) = c.get(&cache_key) {
            cached
        } else {
            let rendered = render_rss_feed(&posts, &now_str);
            let _ = c.put(
                &cache_key,
                JoyRideKind::WorkspaceIndex,
                rendered.clone(),
                Some(3600),
                Some("feed"),
                None,
            );
            rendered
        }
    };

    Ok(text_response("application/rss+xml; charset=utf-8", rss))
}

async fn handle_sitemap(State(state): State<AppState>) -> Result<Response, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let posts = engine
        .content_service()
        .list_public(100, 0)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let xml = render_sitemap(&posts);
    Ok(text_response("application/xml; charset=utf-8", xml))
}

async fn handle_robots_txt() -> Response {
    let robots = "User-agent: *\nAllow: /\nDisallow: /api/\nDisallow: /dashboard\nDisallow: /diagnostics\nDisallow: /metrics\nDisallow: /search\nDisallow: /.well-known/agent.json\n\nSitemap: /sitemap.xml\nLLMs-Txt: /llms.txt\n";
    text_response("text/plain; charset=utf-8", robots.to_string())
}

async fn handle_llms_txt(State(state): State<AppState>) -> Result<Response, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let posts = engine
        .content_service()
        .list_public(50, 0)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let doc = render_llms_txt(&posts);
    Ok(text_response("text/plain; charset=utf-8", doc))
}

fn text_response(content_type: &'static str, body: String) -> Response {
    Response::builder()
        .header(header::CONTENT_TYPE, content_type)
        .header("X-Content-Type-Options", "nosniff")
        .body(body.into())
        .unwrap()
}

async fn handle_agent_manifest() -> Response {
    Json(render_agent_manifest()).into_response()
}

// ----------------------------------------------------------------------------
// Observability & Autonomous Diagnostic Handlers
// ----------------------------------------------------------------------------

async fn handle_healthz() -> &'static str {
    "OK"
}

async fn handle_readyz(State(state): State<AppState>) -> Response {
    let res = state.engine.lock();
    match res {
        Ok(engine) => match engine.diagnostics() {
            Ok(diag) => {
                if diag.state == HealthState::Critical {
                    (
                        StatusCode::SERVICE_UNAVAILABLE,
                        "Critical: Storage lockdown",
                    )
                        .into_response()
                } else {
                    (StatusCode::OK, "Ready").into_response()
                }
            }
            Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "Diagnostics error").into_response(),
        },
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "Engine lock poison").into_response(),
    }
}

async fn handle_metrics(State(state): State<AppState>) -> Result<Response, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let diag = engine
        .diagnostics()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let metrics = render_prometheus_metrics(&diag);
    Ok(text_response(
        "text/plain; version=0.0.4; charset=utf-8",
        metrics,
    ))
}

async fn handle_diagnostics(
    State(state): State<AppState>,
) -> Result<Json<crate::domain::health::SystemDiagnostics>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let diag = engine
        .diagnostics()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(diag))
}

async fn handle_api_status(
    State(state): State<AppState>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let diag = engine
        .diagnostics()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(json!({
        "status": match diag.state {
            HealthState::Green => "green",
            HealthState::Degraded => "degraded",
            HealthState::Critical => "critical",
        },
        "uptime_seconds": diag.uptime_seconds,
        "total_items": diag.total_items,
        "published_items": diag.published_items,
        "quarantined_items": diag.quarantined_items,
        "cas_blobs": diag.cas_blobs,
        "total_storage_bytes": diag.total_storage_bytes,
        "autonomous_ticks_total": diag.autonomous_ticks_total,
        "last_tick_at": diag.last_tick_at
    })))
}

// ----------------------------------------------------------------------------
// API Endpoints
// ----------------------------------------------------------------------------

async fn handle_api_list_posts(
    State(state): State<AppState>,
) -> Result<Json<Vec<crate::domain::content::ContentItem>>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let items = engine
        .content_service()
        .list_all(None)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(items))
}

async fn handle_api_get_post(
    AxPath(slug): AxPath<String>,
    State(state): State<AppState>,
) -> Result<Json<crate::domain::content::ContentItem>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let item = engine
        .content_service()
        .get_by_slug(&slug)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    match item {
        Some(it) => Ok(Json(it)),
        None => Err((StatusCode::NOT_FOUND, format!("Post '{slug}' not found"))),
    }
}

#[derive(Deserialize)]
struct UpdatePostRequest {
    title: String,
    body: String,
    author: Option<String>,
}

async fn handle_api_update_post(
    AxPath(slug): AxPath<String>,
    State(state): State<AppState>,
    Json(payload): Json<UpdatePostRequest>,
) -> Result<Json<crate::domain::content::ContentItem>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let author = payload.author.unwrap_or_else(|| "API".to_string());
    let updated = engine
        .content_service()
        .update_content(&slug, &payload.title, &payload.body, &author)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    let clean_slug = crate::plumbing::slugify(&slug);
    if let Ok(mut c) = engine.cache().lock() {
        c.advance_generation();
        c.invalidate_tag(&format!("post:{}", updated.slug));
        c.invalidate_tag(&format!("post:{clean_slug}"));
    }

    Ok(Json(updated))
}

async fn handle_api_delete_post(
    AxPath(slug): AxPath<String>,
    State(state): State<AppState>,
) -> Result<StatusCode, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let deleted = engine
        .content_service()
        .delete_content(&slug)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;

    if deleted {
        let clean_slug = crate::plumbing::slugify(&slug);
        if let Ok(mut c) = engine.cache().lock() {
            c.advance_generation();
            c.invalidate_tag(&format!("post:{clean_slug}"));
        }
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err((StatusCode::NOT_FOUND, format!("Post '{slug}' not found")))
    }
}

#[derive(Deserialize)]
struct CreatePostRequest {
    slug: String,
    title: String,
    body: String,
    author: Option<String>,
    publish: Option<bool>,
}

async fn handle_api_create_post(
    State(state): State<AppState>,
    Json(payload): Json<CreatePostRequest>,
) -> Result<(StatusCode, Json<crate::domain::content::ContentItem>), (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let content_svc = engine.content_service();
    let author = payload.author.unwrap_or_else(|| "API".to_string());

    let mut item = content_svc
        .create_draft(&payload.slug, &payload.title, &payload.body, &author)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    if payload.publish.unwrap_or(false) {
        item = content_svc
            .publish_now(&item.slug)
            .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    }

    if let Ok(mut c) = engine.cache().lock() {
        c.advance_generation();
    }

    Ok((StatusCode::CREATED, Json(item)))
}

async fn handle_api_get_revisions(
    AxPath(slug): AxPath<String>,
    State(state): State<AppState>,
) -> Result<Json<Vec<crate::domain::content::ContentRevision>>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let content_svc = engine.content_service();
    let item = content_svc
        .get_by_slug(&slug)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("Post '{slug}' not found")))?;
    let revs = content_svc
        .get_revisions(&item.id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(revs))
}

#[derive(Deserialize)]
struct RollbackRequest {
    version: u64,
}

async fn handle_api_rollback(
    AxPath(slug): AxPath<String>,
    State(state): State<AppState>,
    Json(payload): Json<RollbackRequest>,
) -> Result<Json<crate::domain::content::ContentItem>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let restored = engine
        .content_service()
        .rollback_to_revision(&slug, payload.version)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    let clean_slug = crate::plumbing::slugify(&slug);
    if let Ok(mut c) = engine.cache().lock() {
        c.advance_generation();
        c.invalidate_tag(&format!("post:{}", restored.slug));
        c.invalidate_tag(&format!("post:{clean_slug}"));
    }

    Ok(Json(restored))
}

async fn handle_api_heal(
    State(state): State<AppState>,
) -> Result<Json<crate::domain::interfaces::ConsistencyAuditReport>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let (report, _) = engine
        .self_healing()
        .reconcile_and_heal()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(report))
}

async fn handle_api_backup(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let bkp_id = engine
        .preservation()
        .create_verified_backup()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(
        json!({ "backup_id": bkp_id, "status": "created_and_verified" }),
    ))
}

async fn handle_api_list_backups(
    State(state): State<AppState>,
) -> Result<Json<Vec<crate::domain::interfaces::BackupSummary>>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let bkp_engine = engine.backup_engine();
    let bkp = bkp_engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let list = bkp
        .list_backups()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(list))
}

async fn handle_api_list_quarantine(
    State(state): State<AppState>,
) -> Result<Json<Vec<crate::domain::quarantine::QuarantineEntry>>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let rec = engine.reconciler();
    let r = rec
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let list = r
        .list_quarantine()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(list))
}

async fn handle_api_cache_stats(
    State(state): State<AppState>,
) -> Result<Json<crate::domain::joyride::JoyRideStats>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let cache = engine.cache();
    let c = cache
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(c.stats()))
}

async fn handle_api_cache_clear(
    State(state): State<AppState>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let cache = engine.cache();
    let mut c = cache
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    c.clear();
    Ok(Json(json!({ "status": "cache_purged" })))
}

#[derive(Deserialize)]
pub struct QueueQuery {
    pub name: Option<String>,
    pub state: Option<String>,
    pub limit: Option<usize>,
}

async fn handle_api_queue_stats(
    State(state): State<AppState>,
    Query(q): Query<QueueQuery>,
) -> Result<Json<crate::domain::queue::QueueStats>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let queue = engine.queue();
    let q_lock = queue
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(q_lock.stats(q.name.as_deref())))
}

async fn handle_api_queue_jobs(
    State(state): State<AppState>,
    Query(q): Query<QueueQuery>,
) -> Result<Json<Vec<crate::domain::queue::JobRecord>>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let queue = engine.queue();
    let q_lock = queue
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let state_filter = match q.state.as_deref() {
        Some("waiting") => Some(crate::domain::queue::JobState::Waiting),
        Some("active") => Some(crate::domain::queue::JobState::Active),
        Some("delayed") => Some(crate::domain::queue::JobState::Delayed),
        Some("completed") => Some(crate::domain::queue::JobState::Completed),
        Some("failed") => Some(crate::domain::queue::JobState::Failed),
        Some("cancelled") => Some(crate::domain::queue::JobState::Cancelled),
        _ => None,
    };

    let jobs = q_lock.list_jobs(q.name.as_deref(), state_filter, q.limit.unwrap_or(50));
    Ok(Json(jobs))
}

#[derive(Deserialize)]
pub struct EnqueuePayload {
    pub queue: String,
    pub payload: Value,
    pub priority: Option<i32>,
    pub delay_ms: Option<u64>,
    pub idempotency_key: Option<String>,
}

async fn handle_api_queue_enqueue(
    State(state): State<AppState>,
    Json(body): Json<EnqueuePayload>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let queue = engine.queue();
    let mut q_lock = queue
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let job_id = q_lock
        .enqueue(
            &body.queue,
            body.payload,
            body.priority,
            body.delay_ms,
            body.idempotency_key.as_deref(),
        )
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    Ok(Json(json!({ "job_id": job_id, "status": "enqueued" })))
}

#[derive(Deserialize)]
pub struct ExplainQuery {
    pub key: String,
}

async fn handle_api_cache_explain(
    State(state): State<AppState>,
    Query(q): Query<ExplainQuery>,
) -> Result<Json<Option<crate::domain::joyride::JoyRideExplanation>>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let cache = engine.cache();
    let c = cache
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(c.explain(&q.key)))
}

#[derive(Deserialize)]
pub struct JobIdPayload {
    pub job_id: String,
}

async fn handle_api_queue_retry(
    State(state): State<AppState>,
    Json(body): Json<JobIdPayload>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let queue = engine.queue();
    let mut q_lock = queue
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let job = q_lock
        .retry(&body.job_id)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(Json(json!({ "job_id": job.id, "status": "retried" })))
}

#[derive(Deserialize)]
pub struct QueueNamePayload {
    pub queue: String,
}

async fn handle_api_queue_pause(
    State(state): State<AppState>,
    Json(body): Json<QueueNamePayload>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let queue = engine.queue();
    let mut q_lock = queue
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    q_lock.pause(&body.queue);
    Ok(Json(json!({ "queue": body.queue, "status": "paused" })))
}

async fn handle_dashboard(State(state): State<AppState>) -> Result<Response, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let diag = engine
        .diagnostics()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let cache_stats = {
        let c = engine.cache();
        let cache = c
            .lock()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        cache.stats()
    };
    let (queue_stats, recent_jobs) = {
        let q = engine.queue();
        let queue = q
            .lock()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        (queue.stats(None), queue.list_jobs(None, None, 20))
    };

    let html = render_dashboard_page(&diag, &cache_stats, &queue_stats, &recent_jobs);
    Ok(html_response(html))
}

#[derive(Deserialize)]
pub struct InvalidateCachePayload {
    pub key: Option<String>,
    pub prefix: Option<String>,
    pub tag: Option<String>,
    pub scope: Option<String>,
}

async fn handle_api_cache_invalidate(
    State(state): State<AppState>,
    Json(body): Json<InvalidateCachePayload>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let cache = engine.cache();
    let mut c = cache
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let count = if let Some(key) = body.key {
        if c.invalidate(&key) {
            1
        } else {
            0
        }
    } else if let Some(prefix) = body.prefix {
        c.invalidate_prefix(&prefix)
    } else if let Some(tag) = body.tag {
        c.invalidate_tag(&tag)
    } else if let Some(scope) = body.scope {
        c.invalidate_scope(&scope)
    } else {
        0
    };

    Ok(Json(
        json!({ "invalidated_count": count, "status": "invalidated" }),
    ))
}

#[derive(Deserialize, Default)]
pub struct OptionalQueuePayload {
    pub queue: Option<String>,
}

fn parse_optional_queue_payload(
    _headers: &HeaderMap,
    body_bytes: &[u8],
) -> Result<OptionalQueuePayload, (StatusCode, String)> {
    if body_bytes.is_empty() {
        return Ok(OptionalQueuePayload::default());
    }
    serde_json::from_slice::<OptionalQueuePayload>(body_bytes).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            format!("Invalid JSON payload: {e}"),
        )
    })
}

async fn handle_api_queue_retry_all(
    State(state): State<AppState>,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> Result<Json<Value>, (StatusCode, String)> {
    let body = parse_optional_queue_payload(&headers, &body_bytes)?;
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let queue = engine.queue();
    let mut q_lock = queue
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let retried = q_lock
        .retry_all_failed(body.queue.as_deref())
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(
        json!({ "retried_count": retried, "status": "retried" }),
    ))
}

async fn handle_api_queue_clear_failed(
    State(state): State<AppState>,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> Result<Json<Value>, (StatusCode, String)> {
    let body = parse_optional_queue_payload(&headers, &body_bytes)?;
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let queue = engine.queue();
    let mut q_lock = queue
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let cleared = q_lock
        .clear_failed(body.queue.as_deref())
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(
        json!({ "cleared_count": cleared, "status": "cleared" }),
    ))
}

async fn handle_api_queue_promote_delayed(
    State(state): State<AppState>,
    headers: HeaderMap,
    body_bytes: Bytes,
) -> Result<Json<Value>, (StatusCode, String)> {
    let body = parse_optional_queue_payload(&headers, &body_bytes)?;
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let queue = engine.queue();
    let mut q_lock = queue
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let promoted = q_lock
        .promote_delayed(body.queue.as_deref())
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(
        json!({ "promoted_count": promoted, "status": "promoted" }),
    ))
}

async fn handle_api_queue_drain(
    State(state): State<AppState>,
    Json(body): Json<QueueNamePayload>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let queue = engine.queue();
    let mut q_lock = queue
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let drained = q_lock
        .drain(&body.queue)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(
        json!({ "queue": body.queue, "drained_count": drained, "status": "drained" }),
    ))
}

#[derive(Deserialize)]
pub struct ProgressPayload {
    pub job_id: String,
    pub token: String,
    pub progress: u8,
    pub message: Option<String>,
}

async fn handle_api_queue_progress(
    State(state): State<AppState>,
    Json(body): Json<ProgressPayload>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let queue = engine.queue();
    let mut q_lock = queue
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    q_lock
        .update_progress(
            &body.job_id,
            &body.token,
            body.progress,
            body.message.as_deref(),
        )
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(Json(
        json!({ "job_id": body.job_id, "progress": body.progress, "status": "updated" }),
    ))
}

async fn handle_api_queue_resume(
    State(state): State<AppState>,
    Json(body): Json<QueueNamePayload>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let engine = state
        .engine
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let queue = engine.queue();
    let mut q_lock = queue
        .lock()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    q_lock.resume(&body.queue);
    Ok(Json(json!({ "queue": body.queue, "status": "resumed" })))
}
