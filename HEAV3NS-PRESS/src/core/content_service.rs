// [LAYER: CORE]
//! Application Content Service.
//! Coordinates content CRUD, revision history, publishing state machine, and policy validation.

use std::sync::{Arc, Mutex};

use crate::domain::content::{ContentItem, ContentRevision, ContentStatus};
use crate::domain::interfaces::{IContentStore, ItemFilter};
use crate::domain::policy::PublishingPolicy;
use crate::plumbing::slug::slugify;
use crate::plumbing::time::now_utc;

pub struct ContentService {
    store: Arc<Mutex<dyn IContentStore>>,
    policy: PublishingPolicy,
}

impl ContentService {
    pub fn new(store: Arc<Mutex<dyn IContentStore>>, policy: PublishingPolicy) -> Self {
        Self { store, policy }
    }

    /// Creates a new draft item after validating against publishing policy.
    pub fn create_draft(
        &self,
        raw_slug: &str,
        title: &str,
        body: &str,
        author: &str,
    ) -> Result<ContentItem, String> {
        let item = ContentItem::new(raw_slug, title, body, author)?;
        self.policy.validate_item(&item)?;

        let mut store = self.store.lock().map_err(|e| e.to_string())?;

        // Slug uniqueness check
        if store.get_item_by_slug(&item.slug)?.is_some() {
            return Err(format!("An item with slug '{}' already exists", item.slug));
        }

        let initial_rev = item.to_initial_revision();
        store.save_item(&item)?;
        store.save_revision(&initial_rev)?;

        Ok(item)
    }

    /// Updates content item, incrementing version and generating an immutable revision.
    pub fn update_content(
        &self,
        id_or_slug: &str,
        title: &str,
        body: &str,
        author: &str,
    ) -> Result<ContentItem, String> {
        let mut store = self.store.lock().map_err(|e| e.to_string())?;

        let mut item = self
            .find_item_locked(&*store, id_or_slug)?
            .ok_or_else(|| format!("Content '{id_or_slug}' not found"))?;

        let revision = item.update(title, body, author);
        self.policy.validate_item(&item)?;

        store.save_item(&item)?;
        store.save_revision(&revision)?;

        Ok(item)
    }

    /// Updates and persists tags on an existing content item.
    pub fn update_tags(&self, id_or_slug: &str, tags: Vec<String>) -> Result<ContentItem, String> {
        let mut store = self.store.lock().map_err(|e| e.to_string())?;

        let mut item = self
            .find_item_locked(&*store, id_or_slug)?
            .ok_or_else(|| format!("Content '{id_or_slug}' not found"))?;

        item.tags = tags;
        item.updated_at = now_utc();
        self.policy.validate_item(&item)?;
        store.save_item(&item)?;

        Ok(item)
    }

    /// Publishes content immediately.
    pub fn publish_now(&self, id_or_slug: &str) -> Result<ContentItem, String> {
        let mut store = self.store.lock().map_err(|e| e.to_string())?;

        let mut item = self
            .find_item_locked(&*store, id_or_slug)?
            .ok_or_else(|| format!("Content '{id_or_slug}' not found"))?;

        item.publish()?;
        store.save_item(&item)?;

        Ok(item)
    }

    /// Schedules content for autonomous publishing when target timestamp arrives.
    pub fn schedule_publication(
        &self,
        id_or_slug: &str,
        publish_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<ContentItem, String> {
        let mut store = self.store.lock().map_err(|e| e.to_string())?;

        let mut item = self
            .find_item_locked(&*store, id_or_slug)?
            .ok_or_else(|| format!("Content '{id_or_slug}' not found"))?;

        item.schedule(publish_at)?;
        store.save_item(&item)?;

        Ok(item)
    }

    /// Archives content item.
    pub fn archive_content(&self, id_or_slug: &str) -> Result<ContentItem, String> {
        let mut store = self.store.lock().map_err(|e| e.to_string())?;

        let mut item = self
            .find_item_locked(&*store, id_or_slug)?
            .ok_or_else(|| format!("Content '{id_or_slug}' not found"))?;

        item.archive()?;
        store.save_item(&item)?;

        Ok(item)
    }

    /// Deletes content item.
    pub fn delete_content(&self, id_or_slug: &str) -> Result<bool, String> {
        let mut store = self.store.lock().map_err(|e| e.to_string())?;

        if let Some(item) = self.find_item_locked(&*store, id_or_slug)? {
            store.delete_item(&item.id)
        } else {
            Ok(false)
        }
    }

    /// Retrieves an item by slug.
    pub fn get_by_slug(&self, slug: &str) -> Result<Option<ContentItem>, String> {
        let clean = slugify(slug);
        let store = self.store.lock().map_err(|e| e.to_string())?;
        store.get_item_by_slug(&clean)
    }

    /// Retrieves an item by ID.
    pub fn get_by_id(&self, id: &str) -> Result<Option<ContentItem>, String> {
        let store = self.store.lock().map_err(|e| e.to_string())?;
        store.get_item(id)
    }

    /// Lists publicly visible items for unauthenticated website visitors.
    pub fn list_public(&self, limit: usize, offset: usize) -> Result<Vec<ContentItem>, String> {
        let store = self.store.lock().map_err(|e| e.to_string())?;
        let filter = ItemFilter {
            status: Some(ContentStatus::Published(now_utc())),
            limit: Some(limit),
            offset: Some(offset),
            ..Default::default()
        };
        store.list_items(Some(&filter))
    }

    /// Lists items with full filtering options for management.
    pub fn list_all(&self, filter: Option<&ItemFilter>) -> Result<Vec<ContentItem>, String> {
        let store = self.store.lock().map_err(|e| e.to_string())?;
        store.list_items(filter)
    }

    /// Full-text search across published content.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<ContentItem>, String> {
        let store = self.store.lock().map_err(|e| e.to_string())?;
        let filter = ItemFilter {
            status: Some(ContentStatus::Published(now_utc())),
            search_query: Some(query.to_string()),
            limit: Some(limit),
            ..Default::default()
        };
        store.list_items(Some(&filter))
    }

    /// Retrieves revision history for an item.
    pub fn get_revisions(&self, item_id: &str) -> Result<Vec<ContentRevision>, String> {
        let store = self.store.lock().map_err(|e| e.to_string())?;
        store.get_revisions(item_id)
    }

    /// Rolls back an item to a historical revision, creating a new revision reflecting the restoration.
    pub fn rollback_to_revision(
        &self,
        id_or_slug: &str,
        target_version: u64,
    ) -> Result<ContentItem, String> {
        let mut store = self.store.lock().map_err(|e| e.to_string())?;
        let mut item = self
            .find_item_locked(&*store, id_or_slug)?
            .ok_or_else(|| format!("Content '{id_or_slug}' not found"))?;

        let revisions = store.get_revisions(&item.id)?;
        let target_rev = revisions
            .iter()
            .find(|r| r.version == target_version)
            .ok_or_else(|| {
                format!(
                    "Revision version {} not found for item '{}'",
                    target_version, item.slug
                )
            })?;

        let title = target_rev.title.clone();
        let body = target_rev.body.clone();
        let author = format!("{} (revert to v{})", target_rev.author, target_version);

        let new_revision = item.update(&title, &body, &author);
        self.policy.validate_item(&item)?;

        store.save_item(&item)?;
        store.save_revision(&new_revision)?;

        Ok(item)
    }

    fn find_item_locked(
        &self,
        store: &dyn IContentStore,
        id_or_slug: &str,
    ) -> Result<Option<ContentItem>, String> {
        if let Some(item) = store.get_item(id_or_slug)? {
            return Ok(Some(item));
        }
        let clean = slugify(id_or_slug);
        store.get_item_by_slug(&clean)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::file_store::FileContentStore;
    use tempfile::tempdir;

    #[test]
    fn test_content_service_workflow() {
        let dir = tempdir().unwrap();
        let store = Arc::new(Mutex::new(FileContentStore::new(dir.path()).unwrap()));
        let service = ContentService::new(store, PublishingPolicy::default());

        let draft = service
            .create_draft("my-launch", "My Launch", "Initial body", "Author")
            .unwrap();
        assert_eq!(draft.slug, "my-launch");
        assert_eq!(draft.status, ContentStatus::Draft);

        let published = service.publish_now("my-launch").unwrap();
        assert!(published.is_publicly_visible());

        let public_list = service.list_public(10, 0).unwrap();
        assert_eq!(public_list.len(), 1);

        let search_results = service.search("Initial", 10).unwrap();
        assert_eq!(search_results.len(), 1);

        // Update content to v2
        let updated = service
            .update_content("my-launch", "Updated Launch", "Updated body", "Editor")
            .unwrap();
        assert_eq!(updated.version, 2);
        assert_eq!(updated.title, "Updated Launch");

        // Rollback to v1
        let rolled_back = service.rollback_to_revision("my-launch", 1).unwrap();
        assert_eq!(rolled_back.version, 3);
        assert_eq!(rolled_back.title, "My Launch");
        assert_eq!(rolled_back.body, "Initial body");
    }
}
