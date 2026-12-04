// [LAYER: DOMAIN]
//! Self-Governing Policies and Resource Limits.
//! Enforces invariants, validation rules, and bounded autonomous operation.
//! Pure Domain module with 0% I/O.

use serde::{Deserialize, Serialize};

use crate::domain::content::ContentItem;
use crate::plumbing::slug::is_valid_slug;

/// Explicit policies governing content submission and publication.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublishingPolicy {
    pub max_slug_length: usize,
    pub max_body_bytes: usize,
    pub max_title_length: usize,
    pub reserved_slugs: Vec<String>,
}

impl Default for PublishingPolicy {
    fn default() -> Self {
        Self {
            max_slug_length: 100,
            max_body_bytes: 10 * 1024 * 1024, // 10MB
            max_title_length: 300,
            reserved_slugs: vec![
                "api".to_string(),
                "admin".to_string(),
                "healthz".to_string(),
                "readyz".to_string(),
                "metrics".to_string(),
                "diagnostics".to_string(),
                "feed".to_string(),
                "feed.xml".to_string(),
                "feed.atom".to_string(),
                "sitemap".to_string(),
                "sitemap.xml".to_string(),
                "media".to_string(),
                "static".to_string(),
                "search".to_string(),
                "posts".to_string(),
            ],
        }
    }
}

impl PublishingPolicy {
    /// Validates whether a content item satisfies all publication invariants.
    pub fn validate_item(&self, item: &ContentItem) -> Result<(), String> {
        if item.title.trim().is_empty() {
            return Err("Title cannot be empty".to_string());
        }
        if item.title.len() > self.max_title_length {
            return Err(format!(
                "Title exceeds maximum length of {} characters",
                self.max_title_length
            ));
        }
        if item.slug.len() > self.max_slug_length {
            return Err(format!(
                "Slug exceeds maximum length of {} characters",
                self.max_slug_length
            ));
        }
        if !is_valid_slug(&item.slug) {
            return Err(format!("Slug '{}' is not URL-safe", item.slug));
        }
        if self
            .reserved_slugs
            .iter()
            .any(|r| r.eq_ignore_ascii_case(&item.slug))
        {
            return Err(format!("Slug '{}' is reserved by system", item.slug));
        }
        if item.body.len() > self.max_body_bytes {
            return Err(format!(
                "Content body size ({} bytes) exceeds limit ({} bytes)",
                item.body.len(),
                self.max_body_bytes
            ));
        }
        if !item.verify_integrity() {
            return Err("Content failed cryptographic integrity check".to_string());
        }
        Ok(())
    }
}

/// Retention policies for automated lifecycle maintenance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetentionPolicy {
    pub max_revisions_per_item: usize,
    pub max_backups_retained: usize,
    pub auto_archive_stale_days: Option<u32>,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            max_revisions_per_item: 50,
            max_backups_retained: 7,
            auto_archive_stale_days: None,
        }
    }
}

/// Bounded limits on host resource consumption.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceLimits {
    pub min_disk_free_bytes: u64,
    pub max_storage_bytes: u64,
    pub max_memory_mb: u64,
    pub max_consecutive_heal_failures: u32,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            min_disk_free_bytes: 50 * 1024 * 1024, // 50MB
            max_storage_bytes: 1024 * 1024 * 1024, // 1GB
            max_memory_mb: 512,
            max_consecutive_heal_failures: 5,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_publishing_policy_reserved_slugs() {
        let policy = PublishingPolicy::default();
        let mut item = ContentItem::new("healthz", "Health Probe", "Body", "Admin").unwrap();
        // Force the slug to reserved
        item.slug = "healthz".to_string();
        item.sha256_hash =
            crate::domain::content::compute_item_hash(&item.slug, &item.title, &item.body);

        let err = policy.validate_item(&item).unwrap_err();
        assert!(err.contains("reserved by system"));
    }

    #[test]
    fn test_publishing_policy_valid_item() {
        let policy = PublishingPolicy::default();
        let item = ContentItem::new("hello-world", "Hello World", "Content body", "Admin").unwrap();
        assert!(policy.validate_item(&item).is_ok());
    }
}
