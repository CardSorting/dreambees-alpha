// [LAYER: DOMAIN]
//! Pure Domain Content Entities and Lifecycle State Machines.
//! Zero I/O, depends only on plumbing primitives.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::plumbing::hash::sha256_digest;
use crate::plumbing::id::generate_id;
use crate::plumbing::markdown::generate_excerpt;
use crate::plumbing::slug::{is_valid_slug, slugify};
use crate::plumbing::time::now_utc;

/// Lifecycle state for published material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "timestamp")]
#[derive(Default)]
pub enum ContentStatus {
    #[default]
    Draft,
    Scheduled(DateTime<Utc>),
    Published(DateTime<Utc>),
    Archived(DateTime<Utc>),
}

/// Optional structured SEO, editorial, and competitor-comparison metadata.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeoMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default = "default_editorial_kind")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pillar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub competitor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub competitor_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta_description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub og_image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict_tldr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cta_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cta_href: Option<String>,
}

fn default_editorial_kind() -> String {
    "blog".to_string()
}

/// Primary publishing entity in HEAV3NS-PRESS.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentItem {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub body: String,
    pub excerpt: String,
    pub status: ContentStatus,
    pub author: String,
    pub tags: Vec<String>,
    pub locale: String,
    pub translation_group: Option<String>,
    #[serde(default)]
    pub seo: SeoMetadata,
    pub version: u64,
    pub sha256_hash: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl ContentItem {
    /// Creates a new draft ContentItem with computed cryptographic hash.
    pub fn new(raw_slug: &str, title: &str, body: &str, author: &str) -> Result<Self, String> {
        let clean_slug = slugify(raw_slug);
        if !is_valid_slug(&clean_slug) {
            return Err(format!(
                "Invalid slug generated from '{raw_slug}': '{clean_slug}'"
            ));
        }

        let id = generate_id("cnt");
        let now = now_utc();
        let clean_title = title.trim();
        let excerpt = generate_excerpt(body, 160);
        let hash = compute_item_hash(&clean_slug, clean_title, body);

        Ok(Self {
            id,
            slug: clean_slug,
            title: clean_title.to_string(),
            body: body.to_string(),
            excerpt,
            status: ContentStatus::Draft,
            author: author.trim().to_string(),
            tags: Vec::new(),
            locale: "en".to_string(),
            translation_group: None,
            seo: SeoMetadata::default(),
            version: 1,
            sha256_hash: hash,
            created_at: now,
            updated_at: now,
        })
    }

    /// Mutates item with updated title, body, and author, incrementing version and generating a revision snapshot.
    pub fn update(&mut self, title: &str, body: &str, author: &str) -> ContentRevision {
        let old_hash = self.sha256_hash.clone();
        self.version += 1;
        self.title = title.trim().to_string();
        self.body = body.to_string();
        self.author = author.trim().to_string();
        self.excerpt = generate_excerpt(body, 160);
        self.updated_at = now_utc();
        self.sha256_hash = compute_item_hash(&self.slug, &self.title, &self.body);

        ContentRevision {
            id: generate_id("rev"),
            content_id: self.id.clone(),
            version: self.version,
            slug: self.slug.clone(),
            title: self.title.clone(),
            body: self.body.clone(),
            status: self.status.clone(),
            author: self.author.clone(),
            created_at: self.updated_at,
            parent_hash: Some(old_hash),
            sha256_hash: self.sha256_hash.clone(),
        }
    }

    /// Transitions item to Published state immediately.
    pub fn publish(&mut self) -> Result<(), String> {
        let now = now_utc();
        self.status = ContentStatus::Published(now);
        self.updated_at = now;
        Ok(())
    }

    /// Schedules item for publication at a future timestamp.
    pub fn schedule(&mut self, publish_at: DateTime<Utc>) -> Result<(), String> {
        let now = now_utc();
        if publish_at <= now {
            // Already in past or present, publish immediately
            return self.publish();
        }
        self.status = ContentStatus::Scheduled(publish_at);
        self.updated_at = now;
        Ok(())
    }

    /// Archives item.
    pub fn archive(&mut self) -> Result<(), String> {
        let now = now_utc();
        self.status = ContentStatus::Archived(now);
        self.updated_at = now;
        Ok(())
    }

    /// Determines if this item is currently viewable by public unauthenticated readers.
    pub fn is_publicly_visible(&self) -> bool {
        match self.status {
            ContentStatus::Published(pub_time) => pub_time <= now_utc(),
            _ => false,
        }
    }

    /// Verifies cryptographic integrity of the item against bitrot or tampering.
    pub fn verify_integrity(&self) -> bool {
        let computed = compute_item_hash(&self.slug, &self.title, &self.body);
        computed == self.sha256_hash
    }

    /// Creates an initial revision snapshot of the item.
    pub fn to_initial_revision(&self) -> ContentRevision {
        ContentRevision {
            id: generate_id("rev"),
            content_id: self.id.clone(),
            version: self.version,
            slug: self.slug.clone(),
            title: self.title.clone(),
            body: self.body.clone(),
            status: self.status.clone(),
            author: self.author.clone(),
            created_at: self.created_at,
            parent_hash: None,
            sha256_hash: self.sha256_hash.clone(),
        }
    }

    /// Restores content item state from a verified revision.
    pub fn restore_from_revision(&mut self, rev: &ContentRevision) {
        self.version = rev.version;
        self.slug = rev.slug.clone();
        self.title = rev.title.clone();
        self.body = rev.body.clone();
        self.author = rev.author.clone();
        self.status = rev.status.clone();
        self.excerpt = generate_excerpt(&rev.body, 160);
        self.sha256_hash = rev.sha256_hash.clone();
        self.updated_at = now_utc();
    }
}

/// Immutable versioned revision snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentRevision {
    pub id: String,
    pub content_id: String,
    pub version: u64,
    pub slug: String,
    pub title: String,
    pub body: String,
    pub status: ContentStatus,
    pub author: String,
    pub created_at: DateTime<Utc>,
    pub parent_hash: Option<String>,
    pub sha256_hash: String,
}

impl ContentRevision {
    /// Validates the cryptographic integrity of this historical revision.
    pub fn verify_integrity(&self) -> bool {
        let computed = compute_item_hash(&self.slug, &self.title, &self.body);
        computed == self.sha256_hash
    }
}

/// Deterministically computes the SHA-256 hash of canonical content fields.
pub fn compute_item_hash(slug: &str, title: &str, body: &str) -> String {
    let payload = format!("slug:{slug}\ntitle:{title}\nbody:{body}");
    sha256_digest(payload.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_content_lifecycle() {
        let mut item = ContentItem::new(
            "my-first-post",
            "My First Post",
            "Hello world!",
            "Architect",
        )
        .expect("Must create item");

        assert_eq!(item.status, ContentStatus::Draft);
        assert!(!item.is_publicly_visible());
        assert!(item.verify_integrity());

        item.publish().expect("Must publish");
        assert!(item.is_publicly_visible());

        let rev = item.update(
            "My First Post (Updated)",
            "Hello updated world!",
            "Architect",
        );
        assert_eq!(item.version, 2);
        assert!(rev.verify_integrity());
        assert!(item.verify_integrity());
    }

    #[test]
    fn test_content_tampering_detection() {
        let mut item =
            ContentItem::new("secure-post", "Secure Title", "Immutable body", "Admin").unwrap();
        assert!(item.verify_integrity());

        // Tamper with body without updating hash
        item.body = "Tampered body!".to_string();
        assert!(!item.verify_integrity());
    }
}
