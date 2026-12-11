// [LAYER: UI]
//! Stat-verified L1 cached media delivery for `/api/micro/generated/:filename` supporting
//! ETag, `If-None-Match` (`304 Not Modified`), `HEAD`, and RFC 9110 `Range` (`206` / `416`).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use axum::{
    body::Body,
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
};

use crate::core::capability_adapter::epoch_cache::CachedMediaAsset;
use crate::core::AlphaCapabilityAdapter;
use crate::domain::FabricError;
use crate::plumbing::crypto::sha256_hex;

fn parse_single_byte_range(header_val: &str, total: usize) -> Result<Option<(usize, usize)>, ()> {
    let trimmed = header_val.trim();
    let Some(spec) = trimmed.strip_prefix("bytes=") else {
        return Ok(None);
    };
    if spec.contains(',') || total == 0 {
        return Err(());
    }
    let Some((start_s, end_s)) = spec.split_once('-') else {
        return Err(());
    };
    let start_s = start_s.trim();
    let end_s = end_s.trim();
    if start_s.is_empty() {
        let suffix: usize = end_s.parse().map_err(|_| ())?;
        if suffix == 0 {
            return Err(());
        }
        let start = total.saturating_sub(suffix);
        return Ok(Some((start, total - 1)));
    }
    let start: usize = start_s.parse().map_err(|_| ())?;
    if start >= total {
        return Err(());
    }
    let end = if end_s.is_empty() {
        total - 1
    } else {
        let parsed: usize = end_s.parse().map_err(|_| ())?;
        parsed.min(total - 1)
    };
    if end < start {
        return Err(());
    }
    Ok(Some((start, end)))
}

fn etag_matches(headers: &HeaderMap, etag: &str) -> bool {
    let Some(raw) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    raw.split(',').any(|tok| {
        let t = tok.trim();
        t == "*" || t == etag || t.strip_prefix("W/") == Some(etag)
    })
}

pub async fn serve_generated_png(
    adapter: &Arc<AlphaCapabilityAdapter>,
    path: PathBuf,
    filename: &str,
    method: &Method,
    headers: &HeaderMap,
) -> Result<Response, FabricError> {
    let path_for_meta = path.clone();
    let meta = tokio::task::spawn_blocking(move || std::fs::metadata(&path_for_meta))
        .await
        .map_err(|e| FabricError::Internal(format!("media stat task failed: {e}")))?
        .map_err(|_| FabricError::NotFound(format!("generated image '{filename}' not found")))?;

    let len = meta.len();
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);

    let filename_owned = filename.to_string();
    let (asset, cache_status) = adapter
        .load_media_cached_traced(filename, len, mtime_ns, move || async move {
            let bytes = tokio::task::spawn_blocking(move || std::fs::read(&path))
                .await
                .map_err(|e| FabricError::Internal(format!("media read task failed: {e}")))?
                .map_err(|_| {
                    FabricError::NotFound(format!("generated image '{filename_owned}' not found"))
                })?;
            let hash = sha256_hex(&bytes);
            let etag = format!("\"{}\"", &hash[..24]);
            Ok(CachedMediaAsset {
                bytes: Arc::from(bytes.into_boxed_slice()),
                etag,
                len,
                mtime_ns,
            })
        })
        .await?;

    if etag_matches(headers, &asset.etag) {
        let mut resp = StatusCode::NOT_MODIFIED.into_response();
        let h = resp.headers_mut();
        if let Ok(v) = HeaderValue::from_str(&asset.etag) {
            h.insert(header::ETAG, v);
        }
        h.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=31536000, immutable"),
        );
        h.insert(
            "x-cache",
            HeaderValue::from_static(cache_status.as_header_value()),
        );
        return Ok(resp);
    }

    let total = asset.bytes.len();
    if let Some(range_raw) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        match parse_single_byte_range(range_raw, total) {
            Ok(Some((start, end))) => {
                let slice = asset.bytes[start..=end].to_vec();
                let resp = Response::builder()
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_TYPE, "image/png")
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(header::ETAG, asset.etag.as_str())
                    .header(
                        header::CONTENT_RANGE,
                        format!("bytes {start}-{end}/{total}"),
                    )
                    .header(header::CONTENT_LENGTH, slice.len())
                    .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
                    .header("x-cache", cache_status.as_header_value())
                    .body(if *method == Method::HEAD {
                        Body::empty()
                    } else {
                        Body::from(slice)
                    })
                    .map_err(|e| FabricError::Internal(e.to_string()))?;
                return Ok(resp);
            }
            Err(()) => {
                let resp = Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(header::CONTENT_RANGE, format!("bytes */{total}"))
                    .body(Body::empty())
                    .map_err(|e| FabricError::Internal(e.to_string()))?;
                return Ok(resp);
            }
            Ok(None) => {}
        }
    }

    let body = if *method == Method::HEAD {
        Body::empty()
    } else {
        Body::from(asset.bytes.to_vec())
    };
    let resp = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ETAG, asset.etag.as_str())
        .header(header::CONTENT_LENGTH, total)
        .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
        .header("x-cache", cache_status.as_header_value())
        .body(body)
        .map_err(|e| FabricError::Internal(e.to_string()))?;
    Ok(resp)
}
