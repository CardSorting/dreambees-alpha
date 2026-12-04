// [LAYER: DOMAIN]
//! Formal trait contracts for Content persistence.
//! Pure Domain abstraction (0% I/O, no concrete dependencies).

use crate::domain::content::{ContentItem, ContentRevision, ContentStatus};

/// Filtering criteria for content queries.
#[derive(Debug, Clone, Default)]
pub struct ItemFilter {
    pub status: Option<ContentStatus>,
    pub locale: Option<String>,
    pub tag: Option<String>,
    pub author: Option<String>,
    pub search_query: Option<String>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

/// Storage statistics reported by content repository.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct StoreStats {
    pub total_items: usize,
    pub published_items: usize,
    pub draft_items: usize,
    pub scheduled_items: usize,
    pub archived_items: usize,
    pub total_revisions: usize,
    pub data_file_bytes: u64,
}

/// Abstract contract for storing and querying content items and versioned revisions.
pub trait IContentStore: Send + Sync {
    /// Retrieves a single item by unique ID.
    fn get_item(&self, id: &str) -> Result<Option<ContentItem>, String>;

    /// Retrieves a single item by URL-safe slug.
    fn get_item_by_slug(&self, slug: &str) -> Result<Option<ContentItem>, String>;

    /// Lists items according to an optional filter.
    fn list_items(&self, filter: Option<&ItemFilter>) -> Result<Vec<ContentItem>, String>;

    /// Saves or updates a content item atomically.
    fn save_item(&mut self, item: &ContentItem) -> Result<(), String>;

    /// Deletes a content item by ID.
    fn delete_item(&mut self, id: &str) -> Result<bool, String>;

    /// Saves a content revision into the immutable history trail.
    fn save_revision(&mut self, revision: &ContentRevision) -> Result<(), String>;

    /// Retrieves all revisions for a content item, ordered newest to oldest.
    fn get_revisions(&self, item_id: &str) -> Result<Vec<ContentRevision>, String>;

    /// Retrieves the most recent revision that satisfies SHA-256 integrity.
    fn get_latest_valid_revision(&self, item_id: &str) -> Result<Option<ContentRevision>, String>;

    /// Returns storage statistics.
    fn storage_stats(&self) -> Result<StoreStats, String>;

    /// Performs safe compaction / vacuum of the storage journal.
    fn compact(&mut self) -> Result<u64, String>;
}

/// Formal trait alias for FileContentStore implementations.
pub trait IFileContentStore: IContentStore {}
impl<T: IContentStore + ?Sized> IFileContentStore for T {}
