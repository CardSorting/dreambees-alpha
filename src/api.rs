// [LAYER: UI]
//! Axum HTTP router for the single-tenant Dreambees Omega store, cart, checkout, orders, auth, and admin.

use std::path::PathBuf;
use std::sync::Arc;

use axum::{
    body::Body,
    extract::{DefaultBodyLimit, Path, Query, Request, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{delete, get, post, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::json;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use uuid::Uuid;

use crate::core::{
    AlphaCapabilityAdapter, ByokChannelConfigUpdate, ByokChannelVerifyRequest, CacheHitStatus,
    HybridComposeRequest, HybridConfigUpdate, HybridVerifyRequest, PseudoInferenceRequest,
    StoreService,
};
use crate::domain::{
    AciDiscoveryQuery, AddCartItemRequest, AdjustInventoryRequest, ByokChannel,
    ChangePasswordRequest, CheckoutCartRequest, CreateProductRequest, CreatePromotionRequest,
    EvalCase, FabricError, FulfillOrderRequest, IAlphaCapabilityAdapter, LoginRequest, PublicUser,
    RegisterRequest, TransitionOrderRequest, UpdateCartItemRequest, UpdateProductRequest,
    UpdateStoreConfigRequest, UpsertMediaAssetRequest, UpsertPageRequest, UserRole,
    ValidatePromoRequest,
};
use crate::plumbing::crypto::sha256_hex;
use crate::plumbing::sync::SlidingWindowRateLimiter;
use crate::ui::capability_middleware::capability_isolation_middleware;
use crate::ui::media_stream::serve_generated_png;

const MAX_REQUEST_BODY_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone)]
pub struct AppState {
    pub store: StoreService,
    pub capability: Arc<AlphaCapabilityAdapter>,
    pub limiter: Arc<SlidingWindowRateLimiter>,
}

fn build_cors_layer() -> CorsLayer {
    let allow_origin = match std::env::var("DREAMBEES_CORS_ORIGINS") {
        Ok(raw) if raw.trim() == "*" => AllowOrigin::any(),
        Ok(raw) if !raw.trim().is_empty() => {
            let origins: Vec<HeaderValue> = raw
                .split(',')
                .filter_map(|s| HeaderValue::from_str(s.trim()).ok())
                .collect();
            AllowOrigin::list(origins)
        }
        _ => AllowOrigin::list([
            HeaderValue::from_static("http://127.0.0.1:5173"),
            HeaderValue::from_static("http://localhost:5173"),
            HeaderValue::from_static("http://127.0.0.1:8787"),
            HeaderValue::from_static("http://localhost:8787"),
        ]),
    };

    CorsLayer::new()
        .allow_origin(allow_origin)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers([
            header::CONTENT_TYPE,
            header::AUTHORIZATION,
            header::IF_NONE_MATCH,
            header::HeaderName::from_static("x-cart-token"),
        ])
        .expose_headers([
            header::ETAG,
            header::HeaderName::from_static("server-timing"),
            header::HeaderName::from_static("x-capability-lane"),
            header::HeaderName::from_static("x-cache"),
            header::HeaderName::from_static("x-request-id"),
        ])
}

async fn security_headers_middleware(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let req_id = req
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.is_empty() && s.len() <= 64)
        .map(ToString::to_string)
        .unwrap_or_else(|| Uuid::new_v4().simple().to_string());

    let mut resp = next.run(req).await;
    let status = resp.status();
    let headers = resp.headers_mut();
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert("x-frame-options", HeaderValue::from_static("DENY"));
    headers.insert(
        "referrer-policy",
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(
        "content-security-policy",
        HeaderValue::from_static(
            "default-src 'self'; img-src 'self' https: data:; style-src 'self' 'unsafe-inline'; script-src 'self'; object-src 'none'; frame-ancestors 'none'",
        ),
    );
    if let Ok(val) = HeaderValue::from_str(&req_id) {
        headers.insert("x-request-id", val);
    }
    if path.starts_with("/api/auth")
        || path.starts_with("/api/admin")
        || path.starts_with("/api/cart")
        || path.starts_with("/api/orders")
    {
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store, max-age=0"),
        );
    } else if path.starts_with("/assets/")
        && status == StatusCode::OK
        && !headers.contains_key(header::CACHE_CONTROL)
    {
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=31536000, immutable"),
        );
    }
    resp
}

pub fn build_router(store: StoreService) -> Router {
    let capability = store.capability().clone();
    let state = AppState {
        store,
        capability,
        limiter: Arc::new(SlidingWindowRateLimiter::new()),
    };
    let cors = build_cors_layer();

    let api = Router::new()
        .route("/healthz", get(healthz_handler))
        .route("/readyz", get(readyz_handler))
        .route("/api/store", get(get_store_handler))
        .route("/api/pages/:slug", get(get_page_handler))
        .route("/api/catalog", get(list_catalog_handler))
        .route("/api/products/:id", get(get_product_handler))
        .route("/api/cart", get(get_cart_handler))
        .route("/api/cart/items", post(add_cart_item_handler))
        .route(
            "/api/cart/items/:product_id",
            put(update_cart_item_handler)
                .patch(update_cart_item_handler)
                .delete(remove_cart_item_handler),
        )
        .route("/api/cart/promo", post(apply_cart_promo_handler))
        .route("/api/cart/checkout", post(checkout_cart_handler))
        .route("/api/promotions/validate", post(validate_promo_handler))
        .route("/api/orders", get(list_my_orders_handler))
        .route("/api/orders/track", get(track_order_handler))
        .route("/api/auth/register", post(register_handler))
        .route("/api/auth/login", post(login_handler))
        .route("/api/auth/logout", post(logout_handler))
        .route("/api/auth/password", post(change_password_handler))
        .route("/api/auth/me", get(me_handler))
        // GALX Pseudo-Inference Lookup routes
        .route(
            "/api/lookup",
            get(lookup_get_handler).post(lookup_post_handler),
        )
        .route("/api/lookup/assets", get(list_lookup_assets_handler))
        .route(
            "/api/lookup/assets/:image_id",
            get(get_lookup_asset_handler),
        )
        // Embedded HEAV3NS-MICRO Zero-LLM Pseudo-Inference & Hybrid Sunburst routes
        .route("/api/micro/infer", post(micro_infer_handler))
        .route(
            "/api/micro/hybrid/compose",
            post(micro_hybrid_compose_handler),
        )
        .route("/api/micro/hybrid/model", get(micro_hybrid_model_handler))
        .route(
            "/api/micro/hybrid/config",
            post(micro_hybrid_config_handler),
        )
        .route(
            "/api/micro/hybrid/verify",
            post(micro_hybrid_verify_handler),
        )
        // Dedicated BYOK URL schemas: Provider Catalog + Router Health + Image Models vs AI Text Generation Models
        .route("/api/micro/byok", get(micro_byok_overview_handler))
        .route(
            "/api/micro/byok/providers",
            get(micro_byok_providers_handler),
        )
        .route(
            "/api/micro/byok/router/health",
            get(micro_byok_router_health_handler),
        )
        .route(
            "/api/micro/byok/router/reset",
            post(micro_byok_router_reset_handler),
        )
        .route(
            "/api/micro/byok/experiences",
            get(micro_byok_list_experiences_handler).post(micro_byok_record_experience_handler),
        )
        .route(
            "/api/micro/byok/experiences/:review_id",
            delete(micro_byok_delete_experience_handler),
        )
        .route("/api/micro/byok/image", get(micro_byok_image_info_handler))
        .route(
            "/api/micro/byok/image/config",
            post(micro_byok_image_config_handler),
        )
        .route(
            "/api/micro/byok/image/verify",
            post(micro_byok_image_verify_handler),
        )
        .route("/api/micro/byok/text", get(micro_byok_text_info_handler))
        .route(
            "/api/micro/byok/text/config",
            post(micro_byok_text_config_handler),
        )
        .route(
            "/api/micro/byok/text/verify",
            post(micro_byok_text_verify_handler),
        )
        .route(
            "/api/micro/generated/:filename",
            get(micro_generated_image_handler),
        )
        // GALX ACI Image Intelligence & Semantic Discovery routes
        .route("/api/micro/aci/discover", post(micro_aci_discover_handler))
        .route("/api/micro/aci/similar", post(micro_aci_similar_handler))
        .route(
            "/api/micro/aci/understand/:image_id",
            get(micro_aci_understand_handler),
        )
        .route("/api/micro/aci/eval", get(micro_aci_eval_handler))
        .route(
            "/api/micro/aci/compose-retrieve",
            post(micro_aci_compose_retrieve_handler),
        )
        .route("/api/micro/aci/ablation", get(micro_aci_ablation_handler))
        .route(
            "/api/micro/aci/zenith3-eval",
            get(micro_aci_zenith3_eval_handler),
        )
        .route(
            "/api/micro/aci/zenith4-eval",
            get(micro_aci_zenith4_eval_handler),
        )
        .route(
            "/api/micro/aci/vision-status",
            get(micro_aci_vision_status_handler),
        )
        .route(
            "/api/micro/aci/vision-encode",
            post(micro_aci_vision_encode_handler),
        )
        .route(
            "/api/micro/aci/cross-modal-status",
            get(micro_aci_cross_modal_status_handler),
        )
        .route(
            "/api/micro/aci/region-encode",
            post(micro_aci_region_encode_handler),
        )
        .route(
            "/api/micro/aci/feedback",
            get(micro_aci_list_feedback_handler).post(micro_aci_record_feedback_handler),
        )
        .route(
            "/api/micro/aci/cross-modal-index",
            post(micro_aci_cross_modal_index_handler),
        )
        .route(
            "/api/micro/aci/cross-modal-search",
            post(micro_aci_cross_modal_search_handler),
        )
        .route(
            "/api/micro/aci/pixel-analyze",
            post(micro_aci_pixel_analyze_handler),
        )
        .route(
            "/api/micro/sessions",
            get(micro_list_sessions_handler).post(micro_create_session_handler),
        )
        .route(
            "/api/micro/sessions/:session_id",
            get(micro_get_session_handler)
                .patch(micro_rename_session_handler)
                .delete(micro_delete_session_handler),
        )
        .route(
            "/api/micro/sessions/:session_id/revert",
            post(micro_revert_session_handler),
        )
        .route(
            "/api/micro/weights/status",
            get(micro_weights_status_handler),
        )
        .route("/api/micro/styles", get(micro_styles_handler))
        .route("/api/micro/moods", get(micro_moods_handler))
        .route(
            "/api/micro/weights/rebuild",
            post(micro_weights_rebuild_handler),
        )
        // Admin routes
        .route("/api/admin/store", put(admin_update_store_handler))
        .route(
            "/api/admin/products",
            get(admin_list_products_handler).post(admin_create_product_handler),
        )
        .route(
            "/api/admin/products/:id",
            put(admin_update_product_handler).delete(admin_delete_product_handler),
        )
        .route(
            "/api/admin/inventory/adjust",
            post(admin_adjust_inventory_handler),
        )
        .route("/api/admin/orders", get(admin_list_orders_handler))
        .route(
            "/api/admin/orders/:id/status",
            post(admin_transition_order_handler),
        )
        .route(
            "/api/admin/orders/:id/fulfill",
            post(admin_fulfill_order_handler),
        )
        .route(
            "/api/admin/promotions",
            get(admin_list_promotions_handler).post(admin_create_promotion_handler),
        )
        .route(
            "/api/admin/promotions/:code/toggle",
            post(admin_toggle_promotion_handler),
        )
        .route(
            "/api/admin/pages",
            get(admin_list_pages_handler).post(admin_upsert_page_handler),
        )
        .route("/api/admin/pages/:slug", delete(admin_delete_page_handler))
        .route("/api/admin/stats", get(admin_stats_handler))
        .route("/api/admin/compact", post(admin_compact_handler))
        .route(
            "/api/admin/lookup/assets",
            post(admin_upsert_lookup_asset_handler),
        )
        .route(
            "/api/admin/lookup/assets/:image_id",
            delete(admin_delete_lookup_asset_handler),
        )
        .route(
            "/api/admin/lookup/rebuild",
            post(admin_rebuild_lookup_handler),
        )
        .route(
            "/api/admin/lookup/resolve-url",
            post(admin_resolve_lookup_url_handler),
        )
        .route("/api/admin/lookup/stats", get(admin_lookup_stats_handler))
        .route("/api/admin/lookup/batch", post(admin_lookup_batch_handler))
        .route("/api/admin/lookup/eval", post(admin_lookup_eval_handler))
        .layer(middleware::from_fn_with_state(
            state.capability.clone(),
            capability_isolation_middleware,
        ))
        .with_state(state);

    let frontend_dir = std::env::var("DREAMBEES_FRONTEND_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("frontend/dist"));
    let index_html = frontend_dir.join("index.html");

    if index_html.exists() {
        api.fallback_service(
            ServeDir::new(&frontend_dir).not_found_service(ServeFile::new(index_html)),
        )
        .layer(DefaultBodyLimit::max(MAX_REQUEST_BODY_BYTES))
        .layer(middleware::from_fn(security_headers_middleware))
        .layer(cors)
    } else {
        api.fallback(get(missing_frontend_handler))
            .layer(DefaultBodyLimit::max(MAX_REQUEST_BODY_BYTES))
            .layer(middleware::from_fn(security_headers_middleware))
            .layer(cors)
    }
}

async fn missing_frontend_handler() -> impl IntoResponse {
    (
        StatusCode::OK,
        Html("<h1>Dreambees Omega API</h1><p>Frontend build not found at <code>frontend/dist</code>. Run <code>cd frontend && npm run build</code> or start Vite dev server.</p>"),
    )
}

fn json_bytes_response_traced(bytes: Arc<[u8]>, cache_status: CacheHitStatus) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/json"),
            (
                header::HeaderName::from_static("x-cache"),
                cache_status.as_header_value(),
            ),
        ],
        Body::from(bytes.to_vec()),
    )
        .into_response()
}

fn fnv1a_64_bytes(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn sanitize_etag_tag(tag: &str) -> String {
    tag.chars()
        .take(40)
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

fn etag_header_matches(headers: &HeaderMap, etag: &str) -> bool {
    let Some(raw) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let clean_etag = etag.trim().strip_prefix("W/").unwrap_or(etag.trim());
    raw.split(',')
        .map(str::trim)
        .any(|cand| cand == "*" || cand.strip_prefix("W/").unwrap_or(cand) == clean_etag)
}

fn cached_json_bytes_response(
    req_headers: &HeaderMap,
    bytes: Arc<[u8]>,
    etag_tag: &str,
    epoch: u64,
    cache_status: CacheHitStatus,
) -> Response {
    let safe_tag = sanitize_etag_tag(etag_tag);
    let digest = fnv1a_64_bytes(&bytes);
    let etag = format!("W/\"{safe_tag}-e{epoch}-{digest:016x}\"");
    let cdn_header = axum::http::HeaderName::from_static("cdn-cache-control");
    let x_cache_header = axum::http::HeaderName::from_static("x-cache");
    if etag_header_matches(req_headers, &etag) {
        return (
            StatusCode::NOT_MODIFIED,
            [
                (header::ETAG, etag),
                (
                    header::CACHE_CONTROL,
                    "public, max-age=0, must-revalidate".to_string(),
                ),
                (
                    cdn_header,
                    "public, s-maxage=60, stale-while-revalidate=300".to_string(),
                ),
                (header::VARY, "Accept-Encoding".to_string()),
                (x_cache_header, cache_status.as_header_value().to_string()),
            ],
        )
            .into_response();
    }
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/json".to_string()),
            (header::ETAG, etag),
            (
                header::CACHE_CONTROL,
                "public, max-age=0, must-revalidate".to_string(),
            ),
            (
                cdn_header,
                "public, s-maxage=60, stale-while-revalidate=300".to_string(),
            ),
            (header::VARY, "Accept-Encoding".to_string()),
            (x_cache_header, cache_status.as_header_value().to_string()),
        ],
        Body::from(bytes.to_vec()),
    )
        .into_response()
}

fn map_error(err: FabricError) -> Response {
    let (status, code) = match &err {
        FabricError::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
        FabricError::Forbidden(_) => (StatusCode::FORBIDDEN, "forbidden"),
        FabricError::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
        FabricError::Conflict(_) => (StatusCode::CONFLICT, "conflict"),
        FabricError::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
        FabricError::Internal(_) | FabricError::EncryptionError(_) => {
            (StatusCode::INTERNAL_SERVER_ERROR, "internal_error")
        }
    };
    (
        status,
        Json(json!({
            "error": code,
            "message": err.to_string(),
        })),
    )
        .into_response()
}

fn extract_bearer(headers: &HeaderMap) -> Option<String> {
    let val = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let trimmed = val.trim();
    if let Some(rest) = trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
    {
        let tok = rest.trim();
        if !tok.is_empty() {
            return Some(tok.to_string());
        }
    }
    None
}

fn extract_cart_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-cart-token")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 128
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
}

fn rate_limit_key(headers: &HeaderMap, scope: &str) -> String {
    let client = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            headers
                .get("x-cart-token")
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
        })
        .unwrap_or("local");
    format!("{scope}:{client}")
}

fn rate_limited_response() -> Response {
    (
        StatusCode::TOO_MANY_REQUESTS,
        Json(json!({
            "error": "rate_limited",
            "message": "too many requests; please try again shortly",
        })),
    )
        .into_response()
}

fn optional_user(store: &StoreService, headers: &HeaderMap) -> Option<PublicUser> {
    extract_bearer(headers).and_then(|t| store.authenticate_token(&t))
}

fn require_user(store: &StoreService, headers: &HeaderMap) -> Result<PublicUser, FabricError> {
    optional_user(store, headers).ok_or(FabricError::Unauthorized)
}

fn require_admin(store: &StoreService, headers: &HeaderMap) -> Result<PublicUser, FabricError> {
    let user = require_user(store, headers)?;
    if user.role != UserRole::Admin {
        return Err(FabricError::Forbidden("admin role required".to_string()));
    }
    Ok(user)
}

fn resolve_cart_owner(
    store: &StoreService,
    headers: &HeaderMap,
) -> Result<(String, Option<String>), FabricError> {
    let user = optional_user(store, headers);
    let uid = user.as_ref().map(|u| u.id.clone());
    let guest_tok = extract_cart_token(headers);
    let owner_key = StoreService::cart_owner_key(uid.as_deref(), guest_tok.as_deref())?;
    Ok((owner_key, uid))
}

// -----------------------------------------------------------------------------
// Handlers
// -----------------------------------------------------------------------------

async fn healthz_handler() -> impl IntoResponse {
    Json(json!({ "status": "ok", "service": "dreambees-omega" }))
}

async fn readyz_handler(State(state): State<AppState>) -> impl IntoResponse {
    let stats = state.store.persistence_stats();
    let (r2_objects, r2_bytes) = state.store.storage_stats();
    Json(json!({
        "status": "ready",
        "persistence": stats,
        "storage": { "objects": r2_objects, "bytes": r2_bytes }
    }))
}

async fn get_store_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let store = state.store.clone();
    let epoch = state.capability.store_epoch();
    match state
        .capability
        .execute_storefront_json_traced("store", move || async move {
            let config = store.get_store_config();
            let pages: Vec<_> = store
                .list_pages(false)
                .into_iter()
                .map(|p| json!({ "slug": p.slug, "title": p.title, "updated_at": p.updated_at }))
                .collect();
            Ok(json!({ "store": config, "pages": pages }))
        })
        .await
    {
        Ok((bytes, status)) => cached_json_bytes_response(&headers, bytes, "store", epoch, status),
        Err(e) => map_error(e),
    }
}

async fn get_page_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(slug): Path<String>,
) -> Response {
    let key = format!("page:{slug}");
    let store = state.store.clone();
    let slug_owned = slug.clone();
    let epoch = state.capability.store_epoch();
    match state
        .capability
        .execute_storefront_json_traced(
            &key,
            move || async move { store.get_page(&slug_owned, false) },
        )
        .await
    {
        Ok((bytes, status)) => {
            cached_json_bytes_response(&headers, bytes, &format!("page-{slug}"), epoch, status)
        }
        Err(e) => map_error(e),
    }
}

#[derive(Deserialize)]
struct CatalogQuery {
    category: Option<String>,
    q: Option<String>,
}

async fn list_catalog_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<CatalogQuery>,
) -> Response {
    let key = format!(
        "catalog:{}:{}",
        q.category.as_deref().unwrap_or(""),
        q.q.as_deref().unwrap_or("")
    );
    let store = state.store.clone();
    let category = q.category.clone();
    let query = q.q.clone();
    let epoch = state.capability.store_epoch();
    let tag = format!("cat-{}", &sha256_hex(key.as_bytes())[..12]);
    match state
        .capability
        .execute_storefront_json_traced(&key, move || async move {
            let products = store.list_products(false, category.as_deref(), query.as_deref());
            Ok(json!({ "products": products }))
        })
        .await
    {
        Ok((bytes, status)) => cached_json_bytes_response(&headers, bytes, &tag, epoch, status),
        Err(e) => map_error(e),
    }
}

async fn get_product_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let key = format!("product:{id}");
    let store = state.store.clone();
    let id_owned = id.clone();
    let epoch = state.capability.store_epoch();
    match state
        .capability
        .execute_storefront_json_traced(
            &key,
            move || async move { store.get_product(&id_owned, false) },
        )
        .await
    {
        Ok((bytes, status)) => {
            cached_json_bytes_response(&headers, bytes, &format!("prod-{id}"), epoch, status)
        }
        Err(e) => map_error(e),
    }
}

async fn get_cart_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let (owner_key, _) = match resolve_cart_owner(&state.store, &headers) {
        Ok(v) => v,
        Err(e) => return map_error(e),
    };
    Json(state.store.get_cart(&owner_key)).into_response()
}

async fn add_cart_item_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<AddCartItemRequest>,
) -> Response {
    let (owner_key, _) = match resolve_cart_owner(&state.store, &headers) {
        Ok(v) => v,
        Err(e) => return map_error(e),
    };
    match state.store.add_cart_item(&owner_key, req) {
        Ok(cart) => Json(cart).into_response(),
        Err(e) => map_error(e),
    }
}

async fn update_cart_item_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(product_id): Path<String>,
    Json(req): Json<UpdateCartItemRequest>,
) -> Response {
    let (owner_key, _) = match resolve_cart_owner(&state.store, &headers) {
        Ok(v) => v,
        Err(e) => return map_error(e),
    };
    match state.store.update_cart_item(&owner_key, &product_id, req) {
        Ok(cart) => Json(cart).into_response(),
        Err(e) => map_error(e),
    }
}

async fn remove_cart_item_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(product_id): Path<String>,
) -> Response {
    let (owner_key, _) = match resolve_cart_owner(&state.store, &headers) {
        Ok(v) => v,
        Err(e) => return map_error(e),
    };
    match state.store.remove_cart_item(&owner_key, &product_id) {
        Ok(cart) => Json(cart).into_response(),
        Err(e) => map_error(e),
    }
}

#[derive(Deserialize)]
struct ApplyPromoReq {
    code: Option<String>,
}

async fn apply_cart_promo_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ApplyPromoReq>,
) -> Response {
    let (owner_key, _) = match resolve_cart_owner(&state.store, &headers) {
        Ok(v) => v,
        Err(e) => return map_error(e),
    };
    match state.store.apply_promo_to_cart(&owner_key, req.code) {
        Ok(cart) => Json(cart).into_response(),
        Err(e) => map_error(e),
    }
}

async fn checkout_cart_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CheckoutCartRequest>,
) -> Response {
    if state
        .limiter
        .check_and_record(&rate_limit_key(&headers, "checkout"), 20, 60)
        .is_err()
    {
        return rate_limited_response();
    }
    let (owner_key, uid) = match resolve_cart_owner(&state.store, &headers) {
        Ok(v) => v,
        Err(e) => return map_error(e),
    };
    let store = state.store.clone();
    match tokio::task::spawn_blocking(move || store.checkout_cart(&owner_key, uid, req)).await {
        Ok(Ok(order)) => (StatusCode::CREATED, Json(order)).into_response(),
        Ok(Err(e)) => map_error(e),
        Err(e) => map_error(FabricError::Internal(format!("checkout task failed: {e}"))),
    }
}

async fn validate_promo_handler(
    State(state): State<AppState>,
    Json(req): Json<ValidatePromoRequest>,
) -> impl IntoResponse {
    Json(state.store.validate_promotion(req))
}

async fn list_my_orders_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let user = match require_user(&state.store, &headers) {
        Ok(u) => u,
        Err(e) => return map_error(e),
    };
    let orders = state.store.list_orders_for_user(&user.id);
    Json(json!({ "orders": orders })).into_response()
}

#[derive(Deserialize)]
struct TrackOrderQuery {
    order_number: String,
    email: String,
}

async fn track_order_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<TrackOrderQuery>,
) -> Response {
    if state
        .limiter
        .check_and_record(&rate_limit_key(&headers, "track"), 30, 60)
        .is_err()
    {
        return rate_limited_response();
    }
    if q.order_number.trim().is_empty()
        || q.order_number.len() > 64
        || q.email.trim().is_empty()
        || q.email.len() > 254
    {
        return map_error(FabricError::BadRequest(
            "valid order_number and email are required".to_string(),
        ));
    }
    match state.store.track_order(&q.order_number, &q.email) {
        Ok(order) => Json(order).into_response(),
        Err(e) => map_error(e),
    }
}

async fn register_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RegisterRequest>,
) -> Response {
    if state
        .limiter
        .check_and_record(&rate_limit_key(&headers, "register"), 30, 60)
        .is_err()
    {
        return rate_limited_response();
    }
    let guest_tok = extract_cart_token(&headers);
    let store = state.store.clone();
    match tokio::task::spawn_blocking(move || store.register_user(req, guest_tok.as_deref())).await
    {
        Ok(Ok(resp)) => (StatusCode::CREATED, Json(resp)).into_response(),
        Ok(Err(e)) => map_error(e),
        Err(e) => map_error(FabricError::Internal(format!("register task failed: {e}"))),
    }
}

async fn login_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> Response {
    if state
        .limiter
        .check_and_record(&rate_limit_key(&headers, "login"), 30, 60)
        .is_err()
    {
        return rate_limited_response();
    }
    let guest_tok = extract_cart_token(&headers);
    let store = state.store.clone();
    match tokio::task::spawn_blocking(move || store.login_user(req, guest_tok.as_deref())).await {
        Ok(Ok(resp)) => Json(resp).into_response(),
        Ok(Err(e)) => map_error(e),
        Err(e) => map_error(FabricError::Internal(format!("login task failed: {e}"))),
    }
}

async fn logout_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(tok) = extract_bearer(&headers) {
        if let Err(e) = state.store.logout_token(&tok) {
            return map_error(e);
        }
    }
    Json(json!({ "ok": true })).into_response()
}

async fn change_password_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ChangePasswordRequest>,
) -> Response {
    let user = match require_user(&state.store, &headers) {
        Ok(u) => u,
        Err(e) => return map_error(e),
    };
    let store = state.store.clone();
    match tokio::task::spawn_blocking(move || store.change_password(&user.id, req)).await {
        Ok(Ok(resp)) => Json(resp).into_response(),
        Ok(Err(e)) => map_error(e),
        Err(e) => map_error(FabricError::Internal(format!(
            "change_password task failed: {e}"
        ))),
    }
}

async fn me_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    match require_user(&state.store, &headers) {
        Ok(user) => Json(json!({ "user": user })).into_response(),
        Err(e) => map_error(e),
    }
}

// -----------------------------------------------------------------------------
// Admin Handlers
// -----------------------------------------------------------------------------

async fn admin_update_store_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpdateStoreConfigRequest>,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    match state.store.update_store_config(req) {
        Ok(cfg) => Json(cfg).into_response(),
        Err(e) => map_error(e),
    }
}

async fn admin_list_products_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    let products = state.store.list_products(true, None, None);
    Json(json!({ "products": products })).into_response()
}

async fn admin_create_product_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateProductRequest>,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    match state.store.create_product(req) {
        Ok(prod) => (StatusCode::CREATED, Json(prod)).into_response(),
        Err(e) => map_error(e),
    }
}

async fn admin_update_product_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<UpdateProductRequest>,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    match state.store.update_product(&id, req) {
        Ok(prod) => Json(prod).into_response(),
        Err(e) => map_error(e),
    }
}

async fn admin_delete_product_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    match state.store.delete_product(&id) {
        Ok(deleted) => Json(json!({ "deleted": deleted })).into_response(),
        Err(e) => map_error(e),
    }
}

async fn admin_adjust_inventory_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<AdjustInventoryRequest>,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    match state.store.adjust_inventory(req) {
        Ok(prod) => Json(prod).into_response(),
        Err(e) => map_error(e),
    }
}

async fn admin_list_orders_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    let orders = state.store.list_all_orders();
    Json(json!({ "orders": orders })).into_response()
}

async fn admin_transition_order_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<TransitionOrderRequest>,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    match state.store.transition_order(&id, req) {
        Ok(order) => Json(order).into_response(),
        Err(e) => map_error(e),
    }
}

async fn admin_fulfill_order_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<FulfillOrderRequest>,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    match state.store.fulfill_order(&id, req) {
        Ok(order) => Json(order).into_response(),
        Err(e) => map_error(e),
    }
}

async fn admin_list_promotions_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    let promotions = state.store.list_promotions();
    Json(json!({ "promotions": promotions })).into_response()
}

async fn admin_create_promotion_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreatePromotionRequest>,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    match state.store.create_promotion(req) {
        Ok(promo) => (StatusCode::CREATED, Json(promo)).into_response(),
        Err(e) => map_error(e),
    }
}

#[derive(Deserialize)]
struct TogglePromoReq {
    active: bool,
}

async fn admin_toggle_promotion_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(code): Path<String>,
    Json(req): Json<TogglePromoReq>,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    match state.store.toggle_promotion(&code, req.active) {
        Ok(promo) => Json(promo).into_response(),
        Err(e) => map_error(e),
    }
}

async fn admin_list_pages_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    let pages = state.store.list_pages(true);
    Json(json!({ "pages": pages })).into_response()
}

async fn admin_upsert_page_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpsertPageRequest>,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    match state.store.upsert_page(req) {
        Ok(page) => Json(page).into_response(),
        Err(e) => map_error(e),
    }
}

async fn admin_delete_page_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(slug): Path<String>,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    match state.store.delete_page(&slug) {
        Ok(deleted) => Json(json!({ "deleted": deleted })).into_response(),
        Err(e) => map_error(e),
    }
}

async fn admin_stats_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    let persistence = state.store.persistence_stats();
    let (r2_objects, r2_bytes) = state.store.storage_stats();
    Json(json!({
        "persistence": persistence,
        "storage": { "objects": r2_objects, "bytes": r2_bytes }
    }))
    .into_response()
}

async fn admin_compact_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    let store = state.store.clone();
    match tokio::task::spawn_blocking(move || store.force_compact()).await {
        Ok(Ok(())) => Json(json!({ "compacted": true })).into_response(),
        Ok(Err(e)) => map_error(e),
        Err(e) => map_error(FabricError::Internal(format!("compact task failed: {e}"))),
    }
}

#[derive(Deserialize)]
struct LookupQueryParams {
    q: Option<String>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct LookupPostReq {
    prompt: String,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct LookupAssetsFilter {
    status: Option<String>,
}

#[derive(Deserialize)]
struct ResolveUrlReq {
    url: String,
}

async fn lookup_get_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<LookupQueryParams>,
) -> Response {
    let prompt = params.q.unwrap_or_default();
    let limit = params.limit.unwrap_or(10);
    let key = format!("{}:{limit}", prompt.trim());
    let kernel = state.store.lookup_kernel();
    let epoch = state.capability.lookup_epoch();
    let tag = format!("lkp-{}", &sha256_hex(key.as_bytes())[..12]);
    match state
        .capability
        .execute_lookup_json_traced(&key, move || async move {
            tokio::task::spawn_blocking(move || kernel.lookup(&prompt, limit))
                .await
                .map_err(|e| FabricError::Internal(format!("lookup task failed: {e}")))?
        })
        .await
    {
        Ok((bytes, status)) => cached_json_bytes_response(&headers, bytes, &tag, epoch, status),
        Err(e) => map_error(e),
    }
}

async fn lookup_post_handler(
    State(state): State<AppState>,
    Json(req): Json<LookupPostReq>,
) -> Response {
    let limit = req.limit.unwrap_or(10);
    let prompt = req.prompt;
    let key = format!("{}:{limit}", prompt.trim());
    let kernel = state.store.lookup_kernel();
    match state
        .capability
        .execute_lookup_json_traced(&key, move || async move {
            tokio::task::spawn_blocking(move || kernel.lookup(&prompt, limit))
                .await
                .map_err(|e| FabricError::Internal(format!("lookup task failed: {e}")))?
        })
        .await
    {
        Ok((bytes, status)) => json_bytes_response_traced(bytes, status),
        Err(e) => map_error(e),
    }
}

async fn list_lookup_assets_handler(
    State(state): State<AppState>,
    Query(filter): Query<LookupAssetsFilter>,
) -> Response {
    let assets = state
        .store
        .lookup_kernel()
        .list_assets(filter.status.as_deref());
    Json(json!({ "assets": assets })).into_response()
}

async fn get_lookup_asset_handler(
    State(state): State<AppState>,
    Path(image_id): Path<String>,
) -> Response {
    match state.store.lookup_kernel().get_asset(&image_id) {
        Ok(asset) => Json(asset).into_response(),
        Err(e) => map_error(e),
    }
}

async fn admin_upsert_lookup_asset_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpsertMediaAssetRequest>,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    match state.store.lookup_kernel().ingest_asset(req) {
        Ok(asset) => (StatusCode::CREATED, Json(asset)).into_response(),
        Err(e) => map_error(e),
    }
}

async fn admin_delete_lookup_asset_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(image_id): Path<String>,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    match state.store.lookup_kernel().delete_asset(&image_id) {
        Ok(()) => Json(json!({ "deleted": true })).into_response(),
        Err(e) => map_error(e),
    }
}

async fn admin_rebuild_lookup_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    let kernel = state.store.lookup_kernel();
    match tokio::task::spawn_blocking(move || kernel.rebuild_index()).await {
        Ok(Ok(rebuilt)) => Json(json!({ "rebuilt": rebuilt })).into_response(),
        Ok(Err(e)) => map_error(e),
        Err(e) => map_error(FabricError::Internal(format!("rebuild task failed: {e}"))),
    }
}

async fn admin_resolve_lookup_url_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ResolveUrlReq>,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    let kernel = state.store.lookup_kernel();
    match tokio::task::spawn_blocking(move || kernel.resolve_mage_url(&req.url)).await {
        Ok(Ok(trace)) => Json(trace).into_response(),
        Ok(Err(e)) => map_error(e),
        Err(e) => map_error(FabricError::Internal(format!(
            "resolve_url task failed: {e}"
        ))),
    }
}

#[derive(Deserialize)]
struct LookupBatchReq {
    assets: Vec<UpsertMediaAssetRequest>,
}

#[derive(Deserialize)]
struct LookupEvalReq {
    k: Option<usize>,
    cases: Vec<EvalCase>,
}

async fn admin_lookup_stats_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    Json(state.store.lookup_kernel().corpus_stats()).into_response()
}

async fn admin_lookup_batch_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<LookupBatchReq>,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    let kernel = state.store.lookup_kernel();
    match tokio::task::spawn_blocking(move || kernel.ingest_batch(req.assets)).await {
        Ok(report) => Json(report).into_response(),
        Err(e) => map_error(FabricError::Internal(format!(
            "ingest_batch task failed: {e}"
        ))),
    }
}

async fn admin_lookup_eval_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<LookupEvalReq>,
) -> Response {
    if let Err(e) = require_admin(&state.store, &headers) {
        return map_error(e);
    }
    let k = req.k.unwrap_or(5);
    let cases = req.cases;
    let kernel = state.store.lookup_kernel();
    match tokio::task::spawn_blocking(move || kernel.evaluate_retrieval(&cases, k)).await {
        Ok(Ok(report)) => Json(report).into_response(),
        Ok(Err(e)) => map_error(e),
        Err(e) => map_error(FabricError::Internal(format!("eval task failed: {e}"))),
    }
}

// -----------------------------------------------------------------------------
// Embedded HEAV3NS-MICRO Zero-LLM Pseudo-Inference Handlers
// -----------------------------------------------------------------------------

#[derive(Deserialize)]
struct CreateMicroSessionReq {
    title: Option<String>,
}

#[derive(Deserialize)]
struct RebuildWeightsReq {
    max_shards: Option<usize>,
    sync: Option<bool>,
}

async fn micro_infer_handler(
    State(state): State<AppState>,
    Json(req): Json<PseudoInferenceRequest>,
) -> Response {
    let engine = state.store.micro_engine().clone();
    match tokio::task::spawn_blocking(move || engine.infer(req)).await {
        Ok(Ok(resp)) => Json(resp).into_response(),
        Ok(Err(e)) => map_error(e),
        Err(e) => map_error(FabricError::Internal(format!("infer task failed: {e}"))),
    }
}

async fn micro_list_sessions_handler(State(state): State<AppState>) -> Response {
    let sessions = state.store.micro_engine().list_sessions();
    Json(json!({ "sessions": sessions })).into_response()
}

async fn micro_create_session_handler(
    State(state): State<AppState>,
    body: Option<Json<CreateMicroSessionReq>>,
) -> Response {
    let title = body.and_then(|Json(b)| b.title);
    let session = state.store.micro_engine().create_session(title);
    (StatusCode::CREATED, Json(session)).into_response()
}

async fn micro_get_session_handler(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
) -> Response {
    match state.store.micro_engine().get_session(&session_id) {
        Ok(session) => Json(session).into_response(),
        Err(e) => map_error(e),
    }
}

#[derive(Deserialize)]
struct RenameMicroSessionReq {
    title: String,
}

#[derive(Deserialize)]
struct RevertMicroSessionReq {
    turn_id: String,
}

async fn micro_rename_session_handler(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Json(req): Json<RenameMicroSessionReq>,
) -> Response {
    match state
        .store
        .micro_engine()
        .rename_session(&session_id, req.title)
    {
        Ok(session) => Json(session).into_response(),
        Err(e) => map_error(e),
    }
}

async fn micro_revert_session_handler(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Json(req): Json<RevertMicroSessionReq>,
) -> Response {
    match state
        .store
        .micro_engine()
        .revert_session_to_turn(&session_id, &req.turn_id)
    {
        Ok(session) => Json(session).into_response(),
        Err(e) => map_error(e),
    }
}

async fn micro_delete_session_handler(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
) -> Response {
    match state.store.micro_engine().delete_session(&session_id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => map_error(e),
    }
}

async fn micro_weights_status_handler(State(state): State<AppState>) -> Response {
    Json(state.store.micro_engine().weights_status()).into_response()
}

async fn micro_styles_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let engine = state.store.micro_engine().clone();
    let epoch = state.capability.weight_epoch();
    match state
        .capability
        .execute_retrieval_json_traced("styles", move || async move {
            let styles = tokio::task::spawn_blocking(move || engine.available_styles())
                .await
                .map_err(|e| FabricError::Internal(format!("styles task failed: {e}")))?;
            Ok(json!({ "styles": styles }))
        })
        .await
    {
        Ok((bytes, status)) => cached_json_bytes_response(&headers, bytes, "styles", epoch, status),
        Err(e) => map_error(e),
    }
}

async fn micro_moods_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let engine = state.store.micro_engine().clone();
    let epoch = state.capability.weight_epoch();
    match state
        .capability
        .execute_retrieval_json_traced("moods", move || async move {
            let moods = tokio::task::spawn_blocking(move || engine.available_moods())
                .await
                .map_err(|e| FabricError::Internal(format!("moods task failed: {e}")))?;
            Ok(json!({ "moods": moods }))
        })
        .await
    {
        Ok((bytes, status)) => cached_json_bytes_response(&headers, bytes, "moods", epoch, status),
        Err(e) => map_error(e),
    }
}

async fn micro_weights_rebuild_handler(
    State(state): State<AppState>,
    body: Option<Json<RebuildWeightsReq>>,
) -> Response {
    let max_shards = body.as_ref().and_then(|Json(b)| b.max_shards);
    let sync = body.as_ref().and_then(|Json(b)| b.sync).unwrap_or(false);
    if sync {
        let engine = state.store.micro_engine().clone();
        match tokio::task::spawn_blocking(move || {
            let stats = engine.rebuild_weights_sync(max_shards, true)?;
            let status = engine.weights_status();
            Ok::<_, FabricError>((status, stats))
        })
        .await
        {
            Ok(Ok((status, stats))) => Json(json!({
                "status": status,
                "stats": stats
            }))
            .into_response(),
            Ok(Err(e)) => map_error(e),
            Err(e) => map_error(FabricError::Internal(format!(
                "weights rebuild task failed: {e}"
            ))),
        }
    } else {
        let status = state.store.micro_engine().trigger_rebuild_async(max_shards);
        (StatusCode::ACCEPTED, Json(status)).into_response()
    }
}

async fn micro_hybrid_compose_handler(
    State(state): State<AppState>,
    Json(req): Json<HybridComposeRequest>,
) -> Response {
    match state.store.micro_engine().compose_hybrid(req).await {
        Ok(resp) => Json(resp).into_response(),
        Err(e) => map_error(e),
    }
}

async fn micro_hybrid_model_handler(State(state): State<AppState>) -> Response {
    Json(state.store.micro_engine().hybrid_model_info()).into_response()
}

async fn micro_hybrid_config_handler(
    State(state): State<AppState>,
    Json(req): Json<HybridConfigUpdate>,
) -> Response {
    match state.store.micro_engine().update_hybrid_config(req) {
        Ok(info) => Json(info).into_response(),
        Err(e) => map_error(e),
    }
}

async fn micro_hybrid_verify_handler(
    State(state): State<AppState>,
    body: Option<Json<HybridVerifyRequest>>,
) -> Response {
    let req = body.map(|Json(v)| v).unwrap_or_default();
    match state
        .store
        .micro_engine()
        .verify_hybrid_connection(req)
        .await
    {
        Ok(result) => Json(result).into_response(),
        Err(e) => map_error(e),
    }
}

#[derive(Deserialize)]
struct ByokProvidersQuery {
    channel: Option<ByokChannel>,
}

#[derive(Deserialize, Default)]
struct ByokRouterResetReq {
    provider_id: Option<String>,
}

#[derive(Deserialize, Default)]
struct ByokExperiencesQuery {
    channel: Option<ByokChannel>,
    provider_id: Option<String>,
    model_id: Option<String>,
}

async fn micro_byok_overview_handler(State(state): State<AppState>) -> Response {
    Json(state.store.micro_engine().byok_overview()).into_response()
}

async fn micro_byok_providers_handler(
    State(state): State<AppState>,
    Query(q): Query<ByokProvidersQuery>,
) -> Response {
    let providers = state.store.micro_engine().byok_provider_catalog(q.channel);
    Json(json!({ "providers": providers })).into_response()
}

async fn micro_byok_router_health_handler(State(state): State<AppState>) -> Response {
    let health = state.store.micro_engine().byok_router_health();
    Json(json!({ "providers": health })).into_response()
}

async fn micro_byok_router_reset_handler(
    State(state): State<AppState>,
    body: Option<Json<ByokRouterResetReq>>,
) -> Response {
    let req = body.map(|Json(v)| v).unwrap_or_default();
    let health = state
        .store
        .micro_engine()
        .reset_byok_router_circuit(req.provider_id.as_deref());
    Json(json!({ "providers": health })).into_response()
}

async fn micro_byok_list_experiences_handler(
    State(state): State<AppState>,
    Query(q): Query<ByokExperiencesQuery>,
) -> Response {
    let models = state.store.micro_engine().list_byok_model_experiences(
        q.channel,
        q.provider_id.as_deref(),
        q.model_id.as_deref(),
    );
    Json(json!({ "models": models })).into_response()
}

async fn micro_byok_record_experience_handler(
    State(state): State<AppState>,
    Json(req): Json<crate::core::CreateByokModelExperienceRequest>,
) -> Response {
    match state.store.micro_engine().record_byok_model_experience(req) {
        Ok(review) => (StatusCode::CREATED, Json(review)).into_response(),
        Err(e) => map_error(e),
    }
}

async fn micro_byok_delete_experience_handler(
    State(state): State<AppState>,
    Path(review_id): Path<String>,
) -> Response {
    match state
        .store
        .micro_engine()
        .delete_byok_model_experience(&review_id)
    {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => map_error(FabricError::NotFound(format!(
            "experience review '{review_id}' not found"
        ))),
        Err(e) => map_error(e),
    }
}

async fn micro_byok_image_info_handler(State(state): State<AppState>) -> Response {
    Json(
        state
            .store
            .micro_engine()
            .byok_channel_info(ByokChannel::Image),
    )
    .into_response()
}

async fn micro_byok_image_config_handler(
    State(state): State<AppState>,
    Json(req): Json<ByokChannelConfigUpdate>,
) -> Response {
    match state
        .store
        .micro_engine()
        .update_byok_channel_config(ByokChannel::Image, req)
    {
        Ok(info) => Json(info).into_response(),
        Err(e) => map_error(e),
    }
}

async fn micro_byok_image_verify_handler(
    State(state): State<AppState>,
    body: Option<Json<ByokChannelVerifyRequest>>,
) -> Response {
    let req = body.map(|Json(v)| v).unwrap_or_default();
    match state
        .store
        .micro_engine()
        .verify_byok_channel_connection(ByokChannel::Image, req)
        .await
    {
        Ok(result) => Json(result).into_response(),
        Err(e) => map_error(e),
    }
}

async fn micro_byok_text_info_handler(State(state): State<AppState>) -> Response {
    Json(
        state
            .store
            .micro_engine()
            .byok_channel_info(ByokChannel::Text),
    )
    .into_response()
}

async fn micro_byok_text_config_handler(
    State(state): State<AppState>,
    Json(req): Json<ByokChannelConfigUpdate>,
) -> Response {
    match state
        .store
        .micro_engine()
        .update_byok_channel_config(ByokChannel::Text, req)
    {
        Ok(info) => Json(info).into_response(),
        Err(e) => map_error(e),
    }
}

async fn micro_byok_text_verify_handler(
    State(state): State<AppState>,
    body: Option<Json<ByokChannelVerifyRequest>>,
) -> Response {
    let req = body.map(|Json(v)| v).unwrap_or_default();
    match state
        .store
        .micro_engine()
        .verify_byok_channel_connection(ByokChannel::Text, req)
        .await
    {
        Ok(result) => Json(result).into_response(),
        Err(e) => map_error(e),
    }
}

async fn micro_generated_image_handler(
    State(state): State<AppState>,
    Path(filename): Path<String>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    let path = match state.store.micro_engine().generated_image_path(&filename) {
        Ok(p) => p,
        Err(e) => return map_error(e),
    };
    match serve_generated_png(&state.capability, path, &filename, &method, &headers).await {
        Ok(resp) => resp,
        Err(e) => map_error(e),
    }
}

#[derive(Deserialize)]
struct AciSimilarReq {
    image_id: String,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct AciEvalQuery {
    k: Option<usize>,
}

async fn micro_aci_discover_handler(
    State(state): State<AppState>,
    Json(req): Json<AciDiscoveryQuery>,
) -> Response {
    let key = format!("discover:{}", sha256_hex(format!("{req:?}").as_bytes()));
    let engine = state.store.micro_engine().clone();
    match state
        .capability
        .execute_retrieval_json_traced(&key, move || async move {
            tokio::task::spawn_blocking(move || engine.aci_discover(&req))
                .await
                .map_err(|e| FabricError::Internal(format!("discover task failed: {e}")))?
        })
        .await
    {
        Ok((bytes, status)) => json_bytes_response_traced(bytes, status),
        Err(e) => map_error(e),
    }
}

async fn micro_aci_similar_handler(
    State(state): State<AppState>,
    Json(req): Json<AciSimilarReq>,
) -> Response {
    let limit = req.limit.unwrap_or(8);
    let key = format!("similar:{}:{limit}", req.image_id.trim());
    let engine = state.store.micro_engine().clone();
    let image_id = req.image_id;
    match state
        .capability
        .execute_retrieval_json_traced(&key, move || async move {
            tokio::task::spawn_blocking(move || engine.aci_find_similar(&image_id, limit))
                .await
                .map_err(|e| FabricError::Internal(format!("similar task failed: {e}")))?
        })
        .await
    {
        Ok((bytes, status)) => json_bytes_response_traced(bytes, status),
        Err(e) => map_error(e),
    }
}

async fn micro_aci_understand_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(image_id): Path<String>,
) -> Response {
    let key = format!("understand:{}", image_id.trim());
    let engine = state.store.micro_engine().clone();
    let epoch = state.capability.weight_epoch();
    let tag = format!("und-{}", &sha256_hex(key.as_bytes())[..12]);
    match state
        .capability
        .execute_retrieval_json_traced(&key, move || async move {
            tokio::task::spawn_blocking(move || engine.aci_understand_image(&image_id))
                .await
                .map_err(|e| FabricError::Internal(format!("understand task failed: {e}")))?
        })
        .await
    {
        Ok((bytes, status)) => cached_json_bytes_response(&headers, bytes, &tag, epoch, status),
        Err(e) => map_error(e),
    }
}

async fn micro_aci_eval_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<AciEvalQuery>,
) -> Response {
    let k = q.k.unwrap_or(3);
    let key = format!("eval:{k}");
    let engine = state.store.micro_engine().clone();
    let (bytes, status) = state
        .capability
        .execute_eval_json_traced(&key, move || async move {
            tokio::task::spawn_blocking(move || engine.aci_run_eval(k))
                .await
                .unwrap_or_else(|_| crate::domain::AciRetrievalEvaluator::run_standard_benchmark(k))
        })
        .await;
    cached_json_bytes_response(&headers, bytes, &format!("eval-{k}"), 1, status)
}

async fn micro_aci_compose_retrieve_handler(
    State(state): State<AppState>,
    Json(req): Json<crate::domain::ComposedRetrievalRequest>,
) -> Response {
    let key = format!(
        "compose_retrieve:{}",
        sha256_hex(format!("{req:?}").as_bytes())
    );
    let engine = state.store.micro_engine().clone();
    match state
        .capability
        .execute_retrieval_json_traced(&key, move || async move {
            tokio::task::spawn_blocking(move || engine.aci_compose_retrieve(&req))
                .await
                .map_err(|e| FabricError::Internal(format!("compose_retrieve task failed: {e}")))?
        })
        .await
    {
        Ok((bytes, status)) => json_bytes_response_traced(bytes, status),
        Err(e) => map_error(e),
    }
}

async fn micro_aci_ablation_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<AciEvalQuery>,
) -> Response {
    let k = q.k.unwrap_or(3);
    let key = format!("ablation:{k}");
    let engine = state.store.micro_engine().clone();
    let (bytes, status) = state
        .capability
        .execute_eval_json_traced(&key, move || async move {
            tokio::task::spawn_blocking(move || engine.aci_run_ablation(k))
                .await
                .unwrap_or_else(|_| {
                    crate::domain::AciRetrievalEvaluator::run_zenith2_ablation_benchmark(k)
                })
        })
        .await;
    cached_json_bytes_response(&headers, bytes, &format!("ablation-{k}"), 1, status)
}

async fn micro_aci_zenith3_eval_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<AciEvalQuery>,
) -> Response {
    let k = q.k.unwrap_or(3);
    let key = format!("zenith3:{k}");
    let engine = state.store.micro_engine().clone();
    let (bytes, status) = state
        .capability
        .execute_eval_json_traced(&key, move || async move {
            tokio::task::spawn_blocking(move || engine.aci_run_zenith3_eval(k))
                .await
                .unwrap_or_else(|_| {
                    crate::domain::AciRetrievalEvaluator::run_zenith3_hard_benchmark(k)
                })
        })
        .await;
    cached_json_bytes_response(&headers, bytes, &format!("zenith3-{k}"), 1, status)
}

async fn micro_aci_zenith4_eval_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<AciEvalQuery>,
) -> Response {
    let k = q.k.unwrap_or(3);
    let key = format!("zenith4:{k}");
    let engine = state.store.micro_engine().clone();
    let (bytes, status) = state
        .capability
        .execute_eval_json_traced(&key, move || async move {
            tokio::task::spawn_blocking(move || engine.aci_run_zenith4_audit(k))
                .await
                .unwrap_or_else(|_| crate::domain::AciRetrievalEvaluator::run_zenith4_audit(k))
        })
        .await;
    cached_json_bytes_response(&headers, bytes, &format!("zenith4-{k}"), 1, status)
}

async fn micro_aci_vision_status_handler(State(state): State<AppState>) -> Response {
    Json(state.store.micro_engine().aci_vision_status()).into_response()
}

#[derive(Deserialize)]
struct HybridVisionEncodeReq {
    image_base64: String,
    caption: Option<String>,
}

async fn micro_aci_vision_encode_handler(
    State(state): State<AppState>,
    Json(req): Json<HybridVisionEncodeReq>,
) -> Response {
    match state
        .store
        .micro_engine()
        .aci_encode_hybrid_image(&req.image_base64, req.caption.as_deref())
        .await
    {
        Ok((pretrained, pixel_evidence, caption_alignment, used_fallback, fallback_reason)) => {
            Json(json!({
                "pretrained": pretrained,
                "pixel_evidence": pixel_evidence,
                "caption_alignment": caption_alignment,
                "used_fallback": used_fallback,
                "fallback_reason": fallback_reason,
            }))
            .into_response()
        }
        Err(e) => map_error(e),
    }
}

async fn micro_aci_cross_modal_status_handler(State(state): State<AppState>) -> Response {
    Json(state.store.micro_engine().aci_cross_modal_status()).into_response()
}

async fn micro_aci_region_encode_handler(
    State(state): State<AppState>,
    Json(req): Json<HybridVisionEncodeReq>,
) -> Response {
    match state
        .store
        .micro_engine()
        .aci_encode_image_regions(&req.image_base64, req.caption.as_deref())
        .await
    {
        Ok((pretrained, pixel_evidence, caption_alignment, used_fallback, fallback_reason)) => {
            Json(json!({
                "pretrained": pretrained,
                "pixel_evidence": pixel_evidence,
                "caption_alignment": caption_alignment,
                "used_fallback": used_fallback,
                "fallback_reason": fallback_reason,
            }))
            .into_response()
        }
        Err(e) => map_error(e),
    }
}

#[derive(Deserialize)]
struct RecordFeedbackReq {
    #[serde(default)]
    session_id: String,
    image_id: String,
    kind: crate::domain::RelevanceFeedbackKind,
    note: Option<String>,
    #[serde(default)]
    is_persistent_preference: bool,
}

#[derive(Deserialize)]
struct ListFeedbackQuery {
    session_id: Option<String>,
}

async fn micro_aci_record_feedback_handler(
    State(state): State<AppState>,
    Json(req): Json<RecordFeedbackReq>,
) -> Response {
    match state.store.micro_engine().record_relevance_feedback(
        req.session_id,
        req.image_id,
        req.kind,
        req.note,
        req.is_persistent_preference,
    ) {
        Ok(entry) => (StatusCode::CREATED, Json(entry)).into_response(),
        Err(e) => map_error(e),
    }
}

async fn micro_aci_list_feedback_handler(
    State(state): State<AppState>,
    Query(q): Query<ListFeedbackQuery>,
) -> Response {
    let entries = state
        .store
        .micro_engine()
        .list_relevance_feedback(q.session_id.as_deref());
    Json(json!({ "feedback": entries })).into_response()
}

#[derive(Deserialize)]
struct CrossModalIndexReq {
    image_id: String,
    #[serde(default)]
    label: String,
    image_base64: String,
}

#[derive(Deserialize)]
struct CrossModalSearchReq {
    query: String,
    session_id: Option<String>,
    limit: Option<usize>,
}

async fn micro_aci_cross_modal_index_handler(
    State(state): State<AppState>,
    Json(req): Json<CrossModalIndexReq>,
) -> Response {
    match state
        .store
        .micro_engine()
        .aci_index_cross_modal_image(req.image_id, req.label, &req.image_base64)
        .await
    {
        Ok((image_id, dimensions, regions_indexed, latency_ms, cache_hit, contract)) => (
            StatusCode::CREATED,
            Json(json!({
                "image_id": image_id,
                "dimensions": dimensions,
                "regions_indexed": regions_indexed,
                "latency_ms": latency_ms,
                "cache_hit": cache_hit,
                "contract": contract,
            })),
        )
            .into_response(),
        Err(e) => map_error(e),
    }
}

async fn micro_aci_cross_modal_search_handler(
    State(state): State<AppState>,
    Json(req): Json<CrossModalSearchReq>,
) -> Response {
    match state
        .store
        .micro_engine()
        .aci_cross_modal_search(
            &req.query,
            req.session_id.as_deref(),
            req.limit.unwrap_or(10),
        )
        .await
    {
        Ok(resp) => Json(resp).into_response(),
        Err(e) => map_error(e),
    }
}

#[derive(Deserialize)]
struct PixelAnalyzeReq {
    png_base64: String,
    caption: Option<String>,
}

async fn micro_aci_pixel_analyze_handler(
    State(state): State<AppState>,
    Json(req): Json<PixelAnalyzeReq>,
) -> Response {
    let engine = state.store.micro_engine().clone();
    match tokio::task::spawn_blocking(move || {
        engine.aci_analyze_png_pixels(&req.png_base64, req.caption.as_deref())
    })
    .await
    {
        Ok(Ok((evidence, raw_patches, vista_merged_tokens, caption_alignment))) => Json(json!({
            "evidence": evidence,
            "raw_patch_count": raw_patches,
            "vista_merged_token_count": vista_merged_tokens,
            "caption_alignment": caption_alignment,
        }))
        .into_response(),
        Ok(Err(e)) => map_error(e),
        Err(e) => map_error(FabricError::Internal(format!(
            "pixel_analyze task failed: {e}"
        ))),
    }
}
