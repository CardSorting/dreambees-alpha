// [LAYER: DOMAIN]
//! Pure Mage.space URL trace parser, constructor, and text scanner.

use std::collections::BTreeSet;

use crate::domain::lookup::types::MageAssetTrace;
use crate::domain::FabricError;

/// Parses a Mage.space CDN URL of the form:
/// `https://cdn{N}.mage.space/creations/{creation_id}/image/{image_id}.{ext}`
/// or a `resize.mage.space` proxy URL whose final path segment is Base64/Base64URL-encoded.
pub fn parse_mage_url(raw_url: &str) -> Result<MageAssetTrace, FabricError> {
    let trimmed = raw_url.trim();
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or_else(|| {
            FabricError::BadRequest(
                "Mage.space URL must start with https:// or http://".to_string(),
            )
        })?;

    let (host, path_and_query) = without_scheme.split_once('/').ok_or_else(|| {
        FabricError::BadRequest("Mage.space URL is missing an object path".to_string())
    })?;

    let path = path_and_query.split('?').next().unwrap_or(path_and_query);
    let path = path.split('#').next().unwrap_or(path);
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

    if host_matches(host, "pixai.art") {
        return parse_generic_cdn_trace(trimmed, host, path, &segments, "pixai", "webp", false);
    }

    if host_matches(host, "ideogram.ai") {
        return parse_generic_cdn_trace(trimmed, host, path, &segments, "ideogram", "png", true);
    }

    if host_matches(host, "civitai.com") {
        return parse_generic_cdn_trace(trimmed, host, path, &segments, "civitai", "webp", false);
    }

    if host.eq_ignore_ascii_case("cdn.discordapp.com")
        || host.eq_ignore_ascii_case("media.discordapp.net")
    {
        return parse_generic_cdn_trace(trimmed, host, path, &segments, "discord", "png", false);
    }

    if !host_matches(host, "mage.space") {
        return Err(FabricError::BadRequest(format!(
            "unsupported media host '{host}'; expected *.mage.space, *.pixai.art, ideogram.ai, *.civitai.com, or discordapp CDN"
        )));
    }

    if host.eq_ignore_ascii_case("resize.mage.space") {
        let last_seg = segments.last().copied().ok_or_else(|| {
            FabricError::BadRequest("resize.mage.space URL is missing encoded path segment".into())
        })?;
        let b64 = last_seg.split('.').next().unwrap_or(last_seg);
        let decoded = decode_base64_str(b64)?;
        if decoded.contains("resize.mage.space") {
            return Err(FabricError::BadRequest(
                "nested resize.mage.space URL is not allowed".into(),
            ));
        }
        return parse_mage_url(&decoded);
    }

    if segments.len() != 4 || segments[0] != "creations" || segments[2] != "image" {
        return Err(FabricError::BadRequest(format!(
            "unexpected Mage.space path '{path}'; expected creations/<creation_id>/image/<image_id>.<ext>"
        )));
    }

    let creation_id = segments[1].to_string();
    let filename = segments[3];
    let (image_id, ext) = filename.rsplit_once('.').ok_or_else(|| {
        FabricError::BadRequest(format!(
            "Mage.space image filename '{filename}' is missing a file extension"
        ))
    })?;

    if creation_id.is_empty() || image_id.is_empty() || ext.is_empty() {
        return Err(FabricError::BadRequest(
            "Mage.space URL has empty creation_id, image_id, or extension".to_string(),
        ));
    }

    Ok(MageAssetTrace {
        original_url: trimmed.to_string(),
        cdn_host: host.to_string(),
        creation_id,
        image_id: image_id.to_string(),
        file_format: ext.to_ascii_lowercase(),
        object_path: path.to_string(),
    })
}

/// Reconstructs a canonical Mage.space CDN URL from its trace components.
pub fn construct_mage_url(
    cdn_host: &str,
    creation_id: &str,
    image_id: &str,
    file_format: &str,
) -> String {
    let host = if cdn_host.trim().is_empty() {
        "cdn3.mage.space"
    } else {
        cdn_host.trim()
    };
    let ext = file_format.trim().trim_start_matches('.');
    format!("https://{host}/creations/{creation_id}/image/{image_id}.{ext}")
}

/// Discovers and parses unique Mage.space CDN URLs embedded in arbitrary text.
pub fn discover_mage_urls_in_text(text: &str) -> Vec<MageAssetTrace> {
    let mut seen_urls = BTreeSet::new();
    let mut traces = Vec::new();

    let mut search_from = 0usize;
    while let Some(rel_idx) = text[search_from..].find("http") {
        let start = search_from + rel_idx;
        let rest = &text[start..];
        let end = rest
            .find(|c: char| {
                c.is_whitespace()
                    || matches!(c, ')' | ']' | '"' | '\'' | '<' | '>' | ',' | ';' | '`')
            })
            .unwrap_or(rest.len());
        let candidate = rest[..end].trim_end_matches(['.', '!', '?', ':']);
        if candidate.contains("mage.space/creations/") || candidate.contains("resize.mage.space/") {
            if let Ok(trace) = parse_mage_url(candidate) {
                if seen_urls.insert(trace.original_url.clone()) {
                    traces.push(trace);
                }
            }
        }
        search_from = start + end.max(4);
    }

    traces
}

fn decode_base64_str(input: &str) -> Result<String, FabricError> {
    let mut bytes = Vec::with_capacity((input.len() * 3) / 4);
    let mut val: u32 = 0;
    let mut bits: u8 = 0;
    for b in input.bytes() {
        let sextet = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ => {
                return Err(FabricError::BadRequest(
                    "invalid Base64 character in resize.mage.space URL".into(),
                ));
            }
        };
        val = (val << 6) | u32::from(sextet);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push(((val >> bits) & 0xff) as u8);
        }
    }
    String::from_utf8(bytes).map_err(|_| {
        FabricError::BadRequest("decoded resize.mage.space payload is not valid UTF-8".into())
    })
}

fn host_matches(host: &str, domain: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    lower == domain || lower.ends_with(&format!(".{domain}"))
}

fn parse_generic_cdn_trace(
    trimmed_url: &str,
    host: &str,
    path: &str,
    segments: &[&str],
    default_creation: &str,
    default_ext: &str,
    strip_at_suffix: bool,
) -> Result<MageAssetTrace, FabricError> {
    let last_seg = segments.last().copied().ok_or_else(|| {
        FabricError::BadRequest(format!(
            "{default_creation} URL is missing an object path segment"
        ))
    })?;
    let (raw_stem, file_format) = match last_seg.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => {
            (stem, ext.to_ascii_lowercase())
        }
        _ => (last_seg, default_ext.to_string()),
    };
    let image_id = if strip_at_suffix {
        raw_stem
            .split('@')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(raw_stem)
            .to_string()
    } else {
        raw_stem.to_string()
    };
    let creation_id = if segments.len() >= 2 {
        segments[..segments.len() - 1].join("-")
    } else {
        default_creation.to_string()
    };
    Ok(MageAssetTrace {
        original_url: trimmed_url.to_string(),
        cdn_host: host.to_string(),
        creation_id,
        image_id,
        file_format,
        object_path: path.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::parse_mage_url;

    #[test]
    fn parses_resize_mage_space_base64_url() {
        let url = "https://resize.mage.space/plain/dpr:2/width:700/aHR0cHM6Ly9jZG4zLm1hZ2Uuc3BhY2UvY3JlYXRpb25zLzFVNzF3M0dCUnRVUGp2WWFScmE0M0dPWXlZbDIvaW1hZ2UvMjgyZmU2NDhlMDFkNjc4MmYzNmUzYmRiZDk2YmUzYWQuanBn.webp";
        let trace = parse_mage_url(url).expect("should decode resize.mage.space URL");
        assert_eq!(trace.cdn_host, "cdn3.mage.space");
        assert_eq!(trace.creation_id, "1U71w3GBRtUPjvYaRra43GOYyYl2");
        assert_eq!(trace.image_id, "282fe648e01d6782f36e3bdbd96be3ad");
        assert_eq!(trace.file_format, "jpg");
    }

    #[test]
    fn parses_multi_source_media_urls_and_rejects_unknown_hosts() {
        let ideo = parse_mage_url("https://ideogram.ai/assets/image/balanced/response/resp_123@2k")
            .expect("ideogram");
        assert_eq!(ideo.cdn_host, "ideogram.ai");
        assert_eq!(ideo.image_id, "resp_123");
        assert_eq!(ideo.creation_id, "assets-image-balanced-response");
        assert_eq!(ideo.file_format, "png");

        let pixai =
            parse_mage_url("https://images-ng.pixai.art/gi/orig/be2af5ca-dc6b").expect("pixai");
        assert_eq!(pixai.cdn_host, "images-ng.pixai.art");
        assert_eq!(pixai.image_id, "be2af5ca-dc6b");
        assert_eq!(pixai.creation_id, "gi-orig");
        assert_eq!(pixai.file_format, "webp");

        let civ = parse_mage_url(
            "https://image.civitai.com/xG1nkqKTMzGDvpLrqFT7WA/abc-123/width=450/img_9.jpeg",
        )
        .expect("civitai");
        assert_eq!(civ.cdn_host, "image.civitai.com");
        assert_eq!(civ.image_id, "img_9");
        assert_eq!(civ.file_format, "jpeg");

        let disc = parse_mage_url("https://cdn.discordapp.com/attachments/111/222/render.png")
            .expect("discord");
        assert_eq!(disc.cdn_host, "cdn.discordapp.com");
        assert_eq!(disc.image_id, "render");
        assert_eq!(disc.creation_id, "attachments-111-222");
        assert_eq!(disc.file_format, "png");

        assert!(parse_mage_url("https://evil-ideogram.ai/a/b.png").is_err());
        assert!(parse_mage_url("https://example.com/a/b.png").is_err());
    }
}
