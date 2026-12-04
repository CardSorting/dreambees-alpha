// [LAYER: CORE]
//! Self-Preservation Engine.
//! Handles portable Markdown export/import, verified backup creation, and restore verification.

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::domain::backup::BackupManifest;
use crate::domain::content::{ContentItem, ContentStatus};
use crate::domain::interfaces::{IBackupEngine, ICasStorage, IContentStore};
use crate::domain::policy::{PublishingPolicy, RetentionPolicy};
use crate::plumbing::markdown::extract_frontmatter;
use crate::plumbing::time::{format_iso8601, parse_iso8601};

fn sanitize_frontmatter_scalar(raw: &str) -> String {
    raw.replace(['\r', '\n', '\0'], " ")
        .replace("---", "-")
        .trim()
        .to_string()
}

pub struct PreservationEngine {
    store: Arc<Mutex<dyn IContentStore>>,
    _cas: Arc<Mutex<dyn ICasStorage>>,
    backup: Arc<Mutex<dyn IBackupEngine>>,
    policy: PublishingPolicy,
    retention: RetentionPolicy,
}

impl PreservationEngine {
    pub fn new(
        store: Arc<Mutex<dyn IContentStore>>,
        cas: Arc<Mutex<dyn ICasStorage>>,
        backup: Arc<Mutex<dyn IBackupEngine>>,
        policy: PublishingPolicy,
        retention: RetentionPolicy,
    ) -> Self {
        Self {
            store,
            _cas: cas,
            backup,
            policy,
            retention,
        }
    }

    /// Creates an atomic, verified backup and enforces retention limits.
    pub fn create_verified_backup(&self) -> Result<String, String> {
        let store = self.store.lock().map_err(|e| e.to_string())?;
        let items = store.list_items(None)?;

        let mut content_hashes = Vec::new();
        for item in &items {
            content_hashes.push(item.sha256_hash.clone());
        }

        let manifest = BackupManifest::new(items.len(), 0, 0, &content_hashes, Vec::new());

        let mut bkp = self.backup.lock().map_err(|e| e.to_string())?;
        let backup_id = bkp.create_backup(&manifest, &items, &[])?;

        // Prune older backups while keeping at least one verified
        let _ = bkp.prune_backups(self.retention.max_backups_retained);

        Ok(backup_id)
    }

    /// Restores content from a verified backup.
    pub fn restore_from_backup(&self, backup_id: &str) -> Result<usize, String> {
        let mut store = self.store.lock().map_err(|e| e.to_string())?;
        let mut bkp = self.backup.lock().map_err(|e| e.to_string())?;
        let restored_items = bkp.restore_backup(backup_id)?;
        for item in &restored_items {
            self.policy.validate_item(item)?;
        }

        let count = restored_items.len();
        for item in restored_items {
            store.save_item(&item)?;
            if store.get_revisions(&item.id)?.is_empty() {
                let initial_rev = item.to_initial_revision();
                store.save_revision(&initial_rev)?;
            }
        }

        Ok(count)
    }

    /// Exports all content items as standard Markdown files with YAML frontmatter into target directory.
    pub fn export_to_portable_directory<P: AsRef<Path>>(
        &self,
        export_dir: P,
    ) -> Result<usize, String> {
        let dir = export_dir.as_ref();
        fs::create_dir_all(dir)
            .map_err(|e| format!("Failed to create export directory {dir:?}: {e}"))?;

        let store = self.store.lock().map_err(|e| e.to_string())?;
        let items = store.list_items(None)?;

        let mut exported = 0;
        for item in items {
            let status_str = match item.status {
                ContentStatus::Draft => "draft".to_string(),
                ContentStatus::Published(t) => format!("published:{}", format_iso8601(&t)),
                ContentStatus::Scheduled(t) => format!("scheduled:{}", format_iso8601(&t)),
                ContentStatus::Archived(t) => format!("archived:{}", format_iso8601(&t)),
            };

            let frontmatter = format!(
                "---\nid: {}\nslug: {}\ntitle: {}\nstatus: {}\nauthor: {}\ncreated_at: {}\nupdated_at: {}\n---\n",
                sanitize_frontmatter_scalar(&item.id),
                sanitize_frontmatter_scalar(&item.slug),
                sanitize_frontmatter_scalar(&item.title),
                status_str,
                sanitize_frontmatter_scalar(&item.author),
                format_iso8601(&item.created_at),
                format_iso8601(&item.updated_at),
            );

            let full_text = format!("{}{}", frontmatter, item.body);
            let file_path = dir.join(format!("{}.md", item.slug));

            fs::write(&file_path, full_text)
                .map_err(|e| format!("Failed to write export file {file_path:?}: {e}"))?;

            exported += 1;
        }

        Ok(exported)
    }

    /// Imports content items from a portable directory of Markdown files.
    pub fn import_from_portable_directory<P: AsRef<Path>>(
        &self,
        import_dir: P,
    ) -> Result<usize, String> {
        let dir = import_dir.as_ref();
        if !dir.exists() {
            return Err(format!("Import directory {dir:?} does not exist"));
        }

        let mut imported = 0;
        for entry in fs::read_dir(dir).map_err(|e| format!("Failed to read import dir: {e}"))? {
            let entry = entry.map_err(|e| format!("Entry error: {e}"))?;
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("md") {
                let content = fs::read_to_string(&path)
                    .map_err(|e| format!("Failed to read {path:?}: {e}"))?;

                let (fm_opt, body) = extract_frontmatter(&content);
                let default_slug = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("untitled");

                let mut title = default_slug.to_string();
                let mut slug = default_slug.to_string();
                let mut author = "Importer".to_string();
                let mut status = ContentStatus::Draft;
                let mut id_opt = None;
                let mut created_at_opt = None;
                let mut updated_at_opt = None;

                if let Some(fm) = fm_opt {
                    for line in fm.lines() {
                        let parts: Vec<&str> = line.splitn(2, ':').collect();
                        if parts.len() == 2 {
                            let key = parts[0].trim();
                            let val = parts[1].trim();
                            match key {
                                "id" => {
                                    if !val.is_empty()
                                        && val.bytes().all(|b| {
                                            b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
                                        })
                                    {
                                        id_opt = Some(val.to_string());
                                    }
                                }
                                "title" => title = val.to_string(),
                                "slug" => slug = val.to_string(),
                                "author" => author = val.to_string(),
                                "status" => {
                                    if val.eq_ignore_ascii_case("draft") {
                                        status = ContentStatus::Draft;
                                    } else if let Some(time_str) = val.strip_prefix("published:") {
                                        if let Ok(t) = parse_iso8601(time_str) {
                                            status = ContentStatus::Published(t);
                                        }
                                    } else if val.eq_ignore_ascii_case("published") {
                                        status = ContentStatus::Published(
                                            crate::plumbing::time::now_utc(),
                                        );
                                    } else if let Some(time_str) = val.strip_prefix("scheduled:") {
                                        if let Ok(t) = parse_iso8601(time_str) {
                                            status = ContentStatus::Scheduled(t);
                                        }
                                    } else if let Some(time_str) = val.strip_prefix("archived:") {
                                        if let Ok(t) = parse_iso8601(time_str) {
                                            status = ContentStatus::Archived(t);
                                        }
                                    }
                                }
                                "created_at" => {
                                    if let Ok(t) = parse_iso8601(val) {
                                        created_at_opt = Some(t);
                                    }
                                }
                                "updated_at" => {
                                    if let Ok(t) = parse_iso8601(val) {
                                        updated_at_opt = Some(t);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }

                let mut item = ContentItem::new(&slug, &title, &body, &author)?;
                if let Some(id) = id_opt {
                    item.id = id;
                }
                if let Some(created_at) = created_at_opt {
                    item.created_at = created_at;
                }
                if let Some(updated_at) = updated_at_opt {
                    item.updated_at = updated_at;
                }
                item.status = status;
                self.policy.validate_item(&item)?;

                let mut store = self.store.lock().map_err(|e| e.to_string())?;
                if let Some(existing) = store.get_item_by_slug(&item.slug)? {
                    item.id = existing.id;
                }
                store.save_item(&item)?;
                let initial_rev = item.to_initial_revision();
                store.save_revision(&initial_rev)?;
                imported += 1;
            }
        }

        Ok(imported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::content::ContentItem;
    use crate::domain::policy::PublishingPolicy;
    use crate::infrastructure::backup_manager::BackupManager;
    use crate::infrastructure::cas_store::CasStore;
    use crate::infrastructure::file_store::FileContentStore;
    use tempfile::tempdir;

    #[test]
    fn test_portable_export_and_import() {
        let dir = tempdir().unwrap();
        let store = Arc::new(Mutex::new(
            FileContentStore::new(dir.path().join("data")).unwrap(),
        ));
        let cas = Arc::new(Mutex::new(CasStore::new(dir.path().join("cas")).unwrap()));
        let backup = Arc::new(Mutex::new(
            BackupManager::new(dir.path().join("backups")).unwrap(),
        ));

        let engine = PreservationEngine::new(
            store.clone(),
            cas,
            backup,
            PublishingPolicy::default(),
            RetentionPolicy::default(),
        );

        // Save an item to export
        let mut item =
            ContentItem::new("portable-post", "Portable Post", "Content body", "Admin").unwrap();
        item.publish().unwrap();
        store.lock().unwrap().save_item(&item).unwrap();

        let export_dir = dir.path().join("exports");
        let count = engine.export_to_portable_directory(&export_dir).unwrap();
        assert_eq!(count, 1);

        // Verify exported markdown file exists
        assert!(export_dir.join("portable-post.md").exists());

        // Import into fresh store
        let fresh_store = Arc::new(Mutex::new(
            FileContentStore::new(dir.path().join("data2")).unwrap(),
        ));
        let fresh_cas = Arc::new(Mutex::new(CasStore::new(dir.path().join("cas2")).unwrap()));
        let fresh_backup = Arc::new(Mutex::new(
            BackupManager::new(dir.path().join("backups2")).unwrap(),
        ));

        let fresh_engine = PreservationEngine::new(
            fresh_store.clone(),
            fresh_cas,
            fresh_backup,
            PublishingPolicy::default(),
            RetentionPolicy::default(),
        );

        let imported_count = fresh_engine
            .import_from_portable_directory(&export_dir)
            .unwrap();
        assert_eq!(imported_count, 1);

        let item2 = fresh_store
            .lock()
            .unwrap()
            .get_item_by_slug("portable-post")
            .unwrap()
            .unwrap();
        assert_eq!(item2.title, "Portable Post");
        assert_eq!(item2.id, item.id);
        assert_eq!(item2.created_at.timestamp(), item.created_at.timestamp());
        match item2.status {
            ContentStatus::Published(_) => {}
            _ => panic!("Expected status to remain Published"),
        }
    }
}
