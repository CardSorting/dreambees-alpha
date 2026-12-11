// [LAYER: UI]
//! Headless Axum middleware mapping every HTTP endpoint to its sovereign `AlphaCapabilityLane`,
//! enforcing per-lane bulkhead permits, and returning structured HTTP 429 + Retry-After responses.

use std::sync::Arc;
use std::time::Instant;

use axum::{
    extract::{Request, State},
    http::{header, HeaderValue, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

use crate::core::AlphaCapabilityAdapter;
use crate::domain::{AlphaCapabilityLane, CapabilityAdmissionError};

/// Maps an incoming HTTP `(method, path)` to its isolated `AlphaCapabilityLane`.
pub fn classify_http_lane(method: &Method, path: &str) -> AlphaCapabilityLane {
    if path == "/healthz" || path == "/readyz" {
        return AlphaCapabilityLane::Control;
    }
    if path.starts_with("/api/micro/generated/") {
        return AlphaCapabilityLane::MediaDelivery;
    }
    if path == "/api/micro/aci/eval"
        || path == "/api/micro/aci/ablation"
        || path == "/api/micro/aci/zenith3-eval"
        || path == "/api/micro/aci/zenith4-eval"
        || path == "/api/micro/weights/rebuild"
        || path == "/api/admin/lookup/rebuild"
        || path == "/api/admin/lookup/eval"
        || path == "/api/admin/lookup/batch"
        || path == "/api/admin/compact"
    {
        return AlphaCapabilityLane::EvalAndRebuild;
    }
    if path == "/api/micro/hybrid/compose"
        || path == "/api/micro/hybrid/verify"
        || path == "/api/micro/byok/image/verify"
        || path == "/api/micro/byok/text/verify"
        || path == "/api/micro/aci/vision-encode"
        || path == "/api/micro/aci/region-encode"
        || path == "/api/micro/aci/cross-modal-index"
        || path == "/api/micro/aci/cross-modal-search"
    {
        return AlphaCapabilityLane::ExternalBridge;
    }
    if path.starts_with("/api/lookup") || path.starts_with("/api/micro") {
        return AlphaCapabilityLane::RetrievalInference;
    }
    if matches!(*method, Method::GET | Method::HEAD)
        && (path == "/api/store"
            || path == "/api/catalog"
            || path.starts_with("/api/products/")
            || path.starts_with("/api/pages/"))
    {
        return AlphaCapabilityLane::StorefrontRead;
    }
    if path.starts_with("/api/") {
        return AlphaCapabilityLane::CommerceWrite;
    }
    AlphaCapabilityLane::Control
}

pub fn lane_rejection_response(err: &CapabilityAdmissionError) -> Response {
    let mut resp = (
        StatusCode::TOO_MANY_REQUESTS,
        Json(json!({
            "error": err.code(),
            "lane": err.lane().as_str(),
            "retry_after_ms": err.retry_after_ms(),
            "message": err.message(),
        })),
    )
        .into_response();
    let headers = resp.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&err.retry_after_secs().to_string()) {
        headers.insert(header::RETRY_AFTER, v);
    }
    headers.insert(
        "x-capability-lane",
        HeaderValue::from_static(err.lane().as_str()),
    );
    resp
}

fn append_server_timing(resp: &mut Response, metric: &str) {
    if let Ok(val) = HeaderValue::from_str(metric) {
        resp.headers_mut()
            .append(axum::http::HeaderName::from_static("server-timing"), val);
    }
}

pub async fn capability_isolation_middleware(
    State(capability): State<Arc<AlphaCapabilityAdapter>>,
    req: Request,
    next: Next,
) -> Response {
    let lane = classify_http_lane(req.method(), req.uri().path());
    let wait_start = Instant::now();
    let permit = match capability.acquire(lane).await {
        Ok(p) => p,
        Err(err) => {
            let wait_ms = wait_start.elapsed().as_secs_f64() * 1000.0;
            let mut resp = lane_rejection_response(&err);
            append_server_timing(&mut resp, &format!("lane_wait;dur={wait_ms:.2}"));
            return resp;
        }
    };
    let wait_ms = wait_start.elapsed().as_secs_f64() * 1000.0;
    let handler_start = Instant::now();
    let mut resp = next.run(req).await;
    let handler_ms = handler_start.elapsed().as_secs_f64() * 1000.0;
    drop(permit);
    resp.headers_mut()
        .insert("x-capability-lane", HeaderValue::from_static(lane.as_str()));
    append_server_timing(
        &mut resp,
        &format!("lane_wait;dur={wait_ms:.2}, handler;dur={handler_ms:.2}"),
    );
    resp
}
