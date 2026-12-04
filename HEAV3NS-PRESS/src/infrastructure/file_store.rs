// [LAYER: INFRASTRUCTURE]
//! Crash-Resilient, WAL-backed Content Store on Local Filesystem.
//! Implements IContentStore with atomic file writes, crash replay, and vacuum compaction.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::domain::interfaces::{
    ContentItem, ContentRevision, ContentStatus, IContentStore, ItemFilter, StoreStats,
};

/// WAL transaction entry for crash-resilient journal playback.
#[derive(Debug, Clone, Serialize, Deserialize)]
enum WalEntry {
    SaveItem(ContentItem),
    DeleteItem(String),
    SaveRevision(ContentRevision),
}

pub struct FileContentStore {
    data_dir: PathBuf,
    items: HashMap<String, ContentItem>,
    slug_map: HashMap<String, String>,                // slug -> id
    revisions: HashMap<String, Vec<ContentRevision>>, // item_id -> revisions
    wal_path: PathBuf,
    items_path: PathBuf,
    revisions_path: PathBuf,
}

impl FileContentStore {
    /// Opens or bootstraps the file content store.
    /// Replays WAL if the previous process crashed or terminated mid-write.
    pub fn new<P: AsRef<Path>>(data_dir: P) -> Result<Self, String> {
        let dir = data_dir.as_ref().to_path_buf();
        fs::create_dir_all(&dir).map_err(|e| format!("Failed to create data dir {dir:?}: {e}"))?;

        let items_path = dir.join("items.json");
        let revisions_path = dir.join("revisions.json");
        let wal_path = dir.join("wal.log");

        let mut store = Self {
            data_dir: dir,
            items: HashMap::new(),
            slug_map: HashMap::new(),
            revisions: HashMap::new(),
            wal_path,
            items_path,
            revisions_path,
        };

        store.load_snapshot()?;
        store.replay_wal()?;
        store.compact()?;

        Ok(store)
    }

    /// Returns reference to the underlying data directory.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Loads the main JSON snapshots into memory with self-healing recovery.
    /// If items.json or revisions.json contains malformed/corrupted JSON,
    /// archives the corrupted file and reconstructs state from surviving revisions or items.
    fn load_snapshot(&mut self) -> Result<(), String> {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let mut had_corrupted_snapshot = false;

        // 1. Load revisions first so we have the foundation for recovery if items.json is corrupt
        if self.revisions_path.exists() {
            let data = fs::read_to_string(&self.revisions_path)
                .map_err(|e| format!("Failed to read {:?}: {}", self.revisions_path, e))?;
            if !data.trim().is_empty() {
                match serde_json::from_str::<Vec<ContentRevision>>(&data) {
                    Ok(loaded) => {
                        for rev in loaded {
                            self.revisions
                                .entry(rev.content_id.clone())
                                .or_default()
                                .push(rev);
                        }
                    }
                    Err(_) => {
                        // Archive corrupted revisions snapshot
                        let corrupt_path = self
                            .data_dir
                            .join(format!("revisions.corrupted.{now_ms}.json"));
                        let _ = fs::write(&corrupt_path, &data);
                        had_corrupted_snapshot = true;
                    }
                }
            }
        }

        // 2. Load items snapshot
        if self.items_path.exists() {
            let data = fs::read_to_string(&self.items_path)
                .map_err(|e| format!("Failed to read {:?}: {}", self.items_path, e))?;
            if !data.trim().is_empty() {
                match serde_json::from_str::<Vec<ContentItem>>(&data) {
                    Ok(loaded) => {
                        for item in loaded {
                            self.slug_map.insert(item.slug.clone(), item.id.clone());
                            self.items.insert(item.id.clone(), item);
                        }
                    }
                    Err(_) => {
                        // Archive corrupted items snapshot for forensic review
                        let corrupt_path =
                            self.data_dir.join(format!("items.corrupted.{now_ms}.json"));
                        let _ = fs::write(&corrupt_path, &data);
                        had_corrupted_snapshot = true;

                        // Reconstruct items from latest intact revisions
                        for revs in self.revisions.values() {
                            if let Some(latest_rev) = revs.iter().max_by_key(|r| r.version) {
                                let reconstructed = ContentItem {
                                    id: latest_rev.content_id.clone(),
                                    slug: latest_rev.slug.clone(),
                                    title: latest_rev.title.clone(),
                                    body: latest_rev.body.clone(),
                                    excerpt: crate::plumbing::markdown::generate_excerpt(
                                        &latest_rev.body,
                                        160,
                                    ),
                                    status: latest_rev.status.clone(),
                                    author: latest_rev.author.clone(),
                                    tags: Vec::new(),
                                    locale: "en".to_string(),
                                    translation_group: None,
                                    seo: Default::default(),
                                    version: latest_rev.version,
                                    sha256_hash: latest_rev.sha256_hash.clone(),
                                    created_at: latest_rev.created_at,
                                    updated_at: latest_rev.created_at,
                                };
                                self.slug_map
                                    .insert(reconstructed.slug.clone(), reconstructed.id.clone());
                                self.items.insert(reconstructed.id.clone(), reconstructed);
                            }
                        }
                    }
                }
            }
        }

        // 3. If revisions were empty or corrupt but items exist, seed initial revisions
        if self.revisions.is_empty() && !self.items.is_empty() {
            for item in self.items.values() {
                self.revisions
                    .entry(item.id.clone())
                    .or_default()
                    .push(item.to_initial_revision());
            }
            had_corrupted_snapshot = true;
        }

        if had_corrupted_snapshot {
            // Reconcile and save repaired clean snapshots
            let all_items: Vec<&ContentItem> = self.items.values().collect();
            self.atomic_write_json(&self.items_path, &all_items)?;
            let all_revs: Vec<ContentRevision> =
                self.revisions.values().flatten().cloned().collect();
            self.atomic_write_json(&self.revisions_path, &all_revs)?;
        }

        Ok(())
    }

    /// Replays uncompacted WAL entries to recover in-flight writes before crash.
    /// Resilient against power failure / SIGKILL torn writes, corrupted lines mid-file,
    /// and truncated tail bytes.
    fn replay_wal(&mut self) -> Result<(), String> {
        if !self.wal_path.exists() {
            return Ok(());
        }

        let file = File::open(&self.wal_path)
            .map_err(|e| format!("Failed to open WAL {:?}: {}", self.wal_path, e))?;
        let mut reader = BufReader::new(file);
        let mut buf = Vec::new();
        let mut had_corrupted_entries = false;
        let mut corrupted_lines = Vec::new();

        loop {
            buf.clear();
            let bytes_read = match reader.read_until(b'\n', &mut buf) {
                Ok(n) => n,
                Err(_) => {
                    had_corrupted_entries = true;
                    break;
                }
            };
            if bytes_read == 0 {
                break;
            }

            let line_str = match std::str::from_utf8(&buf) {
                Ok(s) => s.trim(),
                Err(_) => {
                    had_corrupted_entries = true;
                    corrupted_lines.push(format!("<non-utf8 bytes len={}>", buf.len()));
                    continue;
                }
            };

            if line_str.is_empty() {
                continue;
            }

            match serde_json::from_str::<WalEntry>(line_str) {
                Ok(entry) => match entry {
                    WalEntry::SaveItem(item) => {
                        if let Some(old_item) = self.items.get(&item.id) {
                            if old_item.slug != item.slug {
                                self.slug_map.remove(&old_item.slug);
                            }
                        }
                        self.slug_map.insert(item.slug.clone(), item.id.clone());
                        self.items.insert(item.id.clone(), item);
                    }
                    WalEntry::DeleteItem(id) => {
                        if let Some(item) = self.items.remove(&id) {
                            self.slug_map.remove(&item.slug);
                        }
                        self.revisions.remove(&id);
                    }
                    WalEntry::SaveRevision(rev) => {
                        let list = self.revisions.entry(rev.content_id.clone()).or_default();
                        if !list.iter().any(|r| r.id == rev.id) {
                            list.push(rev);
                        }
                    }
                },
                Err(err) => {
                    had_corrupted_entries = true;
                    corrupted_lines.push(format!("{line_str} [error: {err}]"));
                    continue;
                }
            }
        }

        if had_corrupted_entries {
            // Self-repair: preserve forensic record of corrupt lines
            let now_ms = chrono::Utc::now().timestamp_millis();
            let corrupt_wal_path = self.data_dir.join(format!("wal.corrupted.{now_ms}.log"));
            let _ = fs::write(&corrupt_wal_path, corrupted_lines.join("\n"));

            // Reconcile clean snapshots and truncate damaged WAL
            let all_items: Vec<&ContentItem> = self.items.values().collect();
            self.atomic_write_json(&self.items_path, &all_items)?;
            let all_revs: Vec<ContentRevision> =
                self.revisions.values().flatten().cloned().collect();
            self.atomic_write_json(&self.revisions_path, &all_revs)?;
            let _ = File::create(&self.wal_path);
        }

        Ok(())
    }

    /// Appends a transaction to the WAL file with immediate fsync.
    fn append_wal(&self, entry: &WalEntry) -> Result<(), String> {
        let json = serde_json::to_string(entry)
            .map_err(|e| format!("Failed to serialize WAL entry: {e}"))?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.wal_path)
            .map_err(|e| format!("Failed to open WAL file for append: {e}"))?;
        writeln!(file, "{json}").map_err(|e| format!("Failed to write to WAL: {e}"))?;
        file.sync_data()
            .map_err(|e| format!("Failed to sync WAL data: {e}"))?;
        Ok(())
    }

    /// Atomically persists a snapshot file via temp file, fsync, rename, and dir sync.
    fn atomic_write_json<T: Serialize>(&self, path: &Path, data: &T) -> Result<(), String> {
        let temp_path = path.with_extension(format!(
            "tmp_{}_{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let serialized = serde_json::to_string_pretty(data)
            .map_err(|e| format!("Failed to serialize JSON snapshot: {e}"))?;

        {
            let mut file = File::create(&temp_path).map_err(|e| {
                format!("Failed to write temporary snapshot file {temp_path:?}: {e}")
            })?;
            std::io::Write::write_all(&mut file, serialized.as_bytes()).map_err(|e| {
                format!("Failed to write temporary snapshot file {temp_path:?}: {e}")
            })?;
            file.sync_all().map_err(|e| {
                format!("Failed to sync temporary snapshot file {temp_path:?}: {e}")
            })?;
        }

        fs::rename(&temp_path, path).map_err(|e| {
            format!("Failed to atomically rename snapshot {temp_path:?} -> {path:?}: {e}")
        })?;

        if let Some(parent) = path.parent() {
            if let Ok(dir) = File::open(parent) {
                let _ = dir.sync_all();
            }
        }

        Ok(())
    }
}

impl IContentStore for FileContentStore {
    fn get_item(&self, id: &str) -> Result<Option<ContentItem>, String> {
        Ok(self.items.get(id).cloned())
    }

    fn get_item_by_slug(&self, slug: &str) -> Result<Option<ContentItem>, String> {
        if let Some(id) = self.slug_map.get(slug) {
            Ok(self.items.get(id).cloned())
        } else {
            Ok(None)
        }
    }

    fn list_items(&self, filter: Option<&ItemFilter>) -> Result<Vec<ContentItem>, String> {
        let mut items: Vec<ContentItem> = self.items.values().cloned().collect();

        if let Some(f) = filter {
            items.retain(|item| {
                if let Some(ref status) = f.status {
                    match (&item.status, status) {
                        (ContentStatus::Draft, ContentStatus::Draft) => {}
                        (
                            ContentStatus::Published(item_ts),
                            ContentStatus::Published(cutoff_ts),
                        ) => {
                            if item_ts > cutoff_ts {
                                return false;
                            }
                        }
                        (ContentStatus::Scheduled(_), ContentStatus::Scheduled(_)) => {}
                        (ContentStatus::Archived(_), ContentStatus::Archived(_)) => {}
                        _ => return false,
                    }
                }
                if let Some(ref loc) = f.locale {
                    if &item.locale != loc {
                        return false;
                    }
                }
                if let Some(ref tag) = f.tag {
                    if !item.tags.contains(tag) {
                        return false;
                    }
                }
                if let Some(ref auth) = f.author {
                    if !item.author.eq_ignore_ascii_case(auth) {
                        return false;
                    }
                }
                if let Some(ref query) = f.search_query {
                    let q = query.to_lowercase();
                    let match_title = item.title.to_lowercase().contains(&q);
                    let match_body = item.body.to_lowercase().contains(&q);
                    let match_slug = item.slug.to_lowercase().contains(&q);
                    if !match_title && !match_body && !match_slug {
                        return false;
                    }
                }
                true
            });

            // Sort newest first
            items.sort_by(|a, b| b.created_at.cmp(&a.created_at));

            let offset = f.offset.unwrap_or(0);
            if offset < items.len() {
                items = items[offset..].to_vec();
            } else {
                items.clear();
            }

            if let Some(limit) = f.limit {
                if items.len() > limit {
                    items.truncate(limit);
                }
            }
        } else {
            items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        }

        Ok(items)
    }

    fn save_item(&mut self, item: &ContentItem) -> Result<(), String> {
        // Enforce slug uniqueness across different IDs
        if let Some(existing_id) = self.slug_map.get(&item.slug) {
            if existing_id != &item.id {
                return Err(format!(
                    "Slug collision: slug '{}' is already bound to item '{}'",
                    item.slug, existing_id
                ));
            }
        }

        // WAL first
        self.append_wal(&WalEntry::SaveItem(item.clone()))?;

        // Update in-memory and clean up old slug if modified
        if let Some(old_item) = self.items.get(&item.id) {
            if old_item.slug != item.slug {
                self.slug_map.remove(&old_item.slug);
            }
        }
        self.slug_map.insert(item.slug.clone(), item.id.clone());
        self.items.insert(item.id.clone(), item.clone());

        // Snapshot update
        let all_items: Vec<&ContentItem> = self.items.values().collect();
        self.atomic_write_json(&self.items_path, &all_items)?;

        Ok(())
    }

    fn delete_item(&mut self, id: &str) -> Result<bool, String> {
        if !self.items.contains_key(id) {
            return Ok(false);
        }
        // WAL durability first: only drop in-memory entries once WAL write succeeds
        self.append_wal(&WalEntry::DeleteItem(id.to_string()))?;
        if let Some(item) = self.items.remove(id) {
            self.slug_map.remove(&item.slug);
            self.revisions.remove(id);
            let all_items: Vec<&ContentItem> = self.items.values().collect();
            self.atomic_write_json(&self.items_path, &all_items)?;
            let all_revs: Vec<ContentRevision> =
                self.revisions.values().flatten().cloned().collect();
            self.atomic_write_json(&self.revisions_path, &all_revs)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn save_revision(&mut self, revision: &ContentRevision) -> Result<(), String> {
        self.append_wal(&WalEntry::SaveRevision(revision.clone()))?;

        let list = self
            .revisions
            .entry(revision.content_id.clone())
            .or_default();
        if !list.iter().any(|r| r.id == revision.id) {
            list.push(revision.clone());
        }

        // Bounded retention: enforce max 50 revisions per item
        const MAX_REVS: usize = 50;
        if list.len() > MAX_REVS {
            list.sort_by(|a, b| a.version.cmp(&b.version));
            let to_drain = list.len() - MAX_REVS;
            list.drain(0..to_drain);
        }

        let all_revs: Vec<ContentRevision> = self.revisions.values().flatten().cloned().collect();
        self.atomic_write_json(&self.revisions_path, &all_revs)?;

        Ok(())
    }

    fn get_revisions(&self, item_id: &str) -> Result<Vec<ContentRevision>, String> {
        let mut revs = self.revisions.get(item_id).cloned().unwrap_or_default();
        revs.sort_by(|a, b| b.version.cmp(&a.version));
        Ok(revs)
    }

    fn get_latest_valid_revision(&self, item_id: &str) -> Result<Option<ContentRevision>, String> {
        let revs = self.get_revisions(item_id)?;
        for rev in revs {
            if rev.verify_integrity() {
                return Ok(Some(rev));
            }
        }
        Ok(None)
    }

    fn storage_stats(&self) -> Result<StoreStats, String> {
        let mut stats = StoreStats {
            total_items: self.items.len(),
            ..Default::default()
        };
        for item in self.items.values() {
            match item.status {
                ContentStatus::Draft => stats.draft_items += 1,
                ContentStatus::Published(_) => stats.published_items += 1,
                ContentStatus::Scheduled(_) => stats.scheduled_items += 1,
                ContentStatus::Archived(_) => stats.archived_items += 1,
            }
        }
        stats.total_revisions = self.revisions.values().map(|r| r.len()).sum();

        let mut bytes = 0u64;
        if self.items_path.exists() {
            bytes += fs::metadata(&self.items_path).map(|m| m.len()).unwrap_or(0);
        }
        if self.revisions_path.exists() {
            bytes += fs::metadata(&self.revisions_path)
                .map(|m| m.len())
                .unwrap_or(0);
        }
        if self.wal_path.exists() {
            bytes += fs::metadata(&self.wal_path).map(|m| m.len()).unwrap_or(0);
        }
        stats.data_file_bytes = bytes;

        Ok(stats)
    }

    fn compact(&mut self) -> Result<u64, String> {
        let initial_wal_len = if self.wal_path.exists() {
            fs::metadata(&self.wal_path).map(|m| m.len()).unwrap_or(0)
        } else {
            0
        };

        // If no WAL entries exist, bypass unnecessary snapshot rewrite
        if initial_wal_len == 0 {
            return Ok(0);
        }

        // Rewrite full snapshots
        let all_items: Vec<&ContentItem> = self.items.values().collect();
        self.atomic_write_json(&self.items_path, &all_items)?;

        let all_revs: Vec<ContentRevision> = self.revisions.values().flatten().cloned().collect();
        self.atomic_write_json(&self.revisions_path, &all_revs)?;

        // Truncate WAL cleanly
        if self.wal_path.exists() {
            File::create(&self.wal_path)
                .map_err(|e| format!("Failed to truncate WAL file {:?}: {}", self.wal_path, e))?;
        }

        Ok(initial_wal_len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_file_store_crud_and_wal_recovery() {
        let dir = tempdir().unwrap();
        let path = dir.path().to_path_buf();

        {
            let mut store = FileContentStore::new(&path).unwrap();
            let mut item = ContentItem::new("first-post", "First Post", "Hello", "Admin").unwrap();
            store.save_item(&item).unwrap();

            let rev = item.update("First Post (Rev)", "Hello World", "Admin");
            store.save_item(&item).unwrap();
            store.save_revision(&rev).unwrap();

            assert_eq!(store.storage_stats().unwrap().total_items, 1);
        }

        // Simulate reopening after shutdown / crash
        {
            let store = FileContentStore::new(&path).unwrap();
            let retrieved = store
                .get_item_by_slug("first-post")
                .unwrap()
                .expect("Must find item");
            assert_eq!(retrieved.title, "First Post (Rev)");
            assert_eq!(store.get_revisions(&retrieved.id).unwrap().len(), 1);
        }
    }

    #[test]
    fn test_wal_torn_write_and_utf8_recovery() {
        let dir = tempdir().unwrap();
        let path = dir.path().to_path_buf();

        {
            let mut store = FileContentStore::new(&path).unwrap();
            let item =
                ContentItem::new("valid-item", "Valid Item", "Committed body", "Admin").unwrap();
            store.save_item(&item).unwrap();
        }

        // Simulate crash mid-write appending torn non-UTF8 bytes and partial JSON line to WAL
        let wal_path = path.join("wal.log");
        {
            let mut f = OpenOptions::new().append(true).open(&wal_path).unwrap();
            f.write_all(b"{\"SaveItem\":{\"id\":\"cnt_incomplete_torn")
                .unwrap();
            f.write_all(&[0xF0, 0x90, 0x80]).unwrap(); // truncated 4-byte UTF-8 sequence
            f.flush().unwrap();
        }

        // Must successfully recover valid transactions and truncate damaged tail without crashing
        {
            let store = FileContentStore::new(&path).unwrap();
            let item = store
                .get_item_by_slug("valid-item")
                .unwrap()
                .expect("Must recover valid item");
            assert_eq!(item.title, "Valid Item");
        }
    }

    #[test]
    fn test_slug_map_update_cleanup() {
        let dir = tempdir().unwrap();
        let path = dir.path().to_path_buf();

        let mut store = FileContentStore::new(&path).unwrap();
        let mut item =
            ContentItem::new("original-slug", "Original Title", "Body", "Admin").unwrap();
        store.save_item(&item).unwrap();

        assert!(store.get_item_by_slug("original-slug").unwrap().is_some());

        // Update item with a new slug
        item.slug = "updated-slug".to_string();
        store.save_item(&item).unwrap();

        assert!(store.get_item_by_slug("updated-slug").unwrap().is_some());
        // Old slug MUST no longer return the item
        assert!(store.get_item_by_slug("original-slug").unwrap().is_none());
    }
}
