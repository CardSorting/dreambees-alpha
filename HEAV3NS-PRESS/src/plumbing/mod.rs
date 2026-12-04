// [LAYER: PLUMBING]
//! Plumbing layer: leaf utilities with zero upward zone imports and zero mutable module state.

pub mod hash;
pub mod id;
pub mod markdown;
pub mod markdown_editorial;
pub mod slug;
pub mod time;

pub use self::hash::{compute_merkle_root, sha256_digest, sha256_raw, verify_hash};
pub use self::id::{generate_id, generate_token};
pub use self::markdown::{
    count_words, escape_html, estimate_reading_time, extract_frontmatter, generate_excerpt,
    markdown_to_html,
};
pub use self::markdown_editorial::{
    extract_faqs, extract_toc, heading_id_anchor, parse_frontmatter_map, strip_inline_markdown,
    MarkdownFaqItem, MarkdownTocEntry,
};
pub use self::slug::{is_valid_slug, slugify};
pub use self::time::{format_iso8601, now_iso8601, now_utc, parse_iso8601};
