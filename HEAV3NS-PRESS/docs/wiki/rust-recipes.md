<!-- [LAYER: UI] -->
# Rust Joyzoning Cookbook

<p align="center">
  <a href="README.md">Wiki Hub</a> ·
  <a href="../CODEBASE_STANDARDS.md">Codebase Standards</a> ·
  <a href="../PROJECT_MAP.md">Project Map</a> ·
  <a href="../adr/0002-zero-io-domain-and-joyzoning-architecture.md">ADR-0002</a>
</p>

A practical code cookbook for writing Joyzoned, zero-I/O Rust modules adhering to the **HEAV3NS-PRESS** architectural standards.

---

## 1. Top-of-File Header Syntax

Every Rust file must declare its architectural layer on line 1:

```rust
// [LAYER: DOMAIN]
// or
// [LAYER: CORE]
// or
// [LAYER: INFRASTRUCTURE]
// or
// [LAYER: PLUMBING]
// or
// [LAYER: UI]
```

---

## 2. Defining Trait Interfaces in Domain (`src/domain/interfaces/`)

Always prefix domain interfaces with `I`. Keep signatures pure and generic over Send + Sync:

```rust
// [LAYER: DOMAIN]
use crate::domain::content::{ContentItem, ContentRevision};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("Item not found: {0}")]
    NotFound(String),
    #[error("Storage failure: {0}")]
    IoFailure(String),
}

pub trait IContentStore: Send + Sync {
    fn get_item(&self, slug: &str) -> Result<Option<ContentItem>, StoreError>;
    fn put_item(&self, item: &ContentItem) -> Result<(), StoreError>;
    fn list_items(&self) -> Result<Vec<ContentItem>, StoreError>;
}
```

---

## 3. Implementing Infrastructure Adapters (`src/infrastructure/`)

Infrastructure structs implement domain traits:

```rust
// [LAYER: INFRASTRUCTURE]
use crate::domain::content::ContentItem;
use crate::domain::interfaces::{IContentStore, StoreError};
use std::fs;
use std::path::PathBuf;

pub struct FileContentStore {
    root_dir: PathBuf,
}

impl FileContentStore {
    pub fn new(root_dir: impl Into<PathBuf>) -> Self {
        Self { root_dir: root_dir.into() }
    }
}

impl IContentStore for FileContentStore {
    fn get_item(&self, slug: &str) -> Result<Option<ContentItem>, StoreError> {
        let file_path = self.root_dir.join(format!("{}.json", slug));
        if !file_path.exists() {
            return Ok(None);
        }
        let data = fs::read_to_string(&file_path)
            .map_err(|e| StoreError::IoFailure(e.to_string()))?;
        let item: ContentItem = serde_json::from_str(&data)
            .map_err(|e| StoreError::IoFailure(e.to_string()))?;
        Ok(Some(item))
    }

    fn put_item(&self, item: &ContentItem) -> Result<(), StoreError> {
        // Implement atomic write
        Ok(())
    }

    fn list_items(&self) -> Result<Vec<ContentItem>, StoreError> {
        // Implement directory listing
        Ok(vec![])
    }
}
```

---

## 4. Consuming Traits in Core Orchestrators (`src/core/`)

Core orchestrators hold trait references (`Arc<dyn IContentStore>`), completely decoupled from filesystem specifics:

```rust
// [LAYER: CORE]
use crate::domain::interfaces::IContentStore;
use std::sync::Arc;

pub struct ContentService {
    store: Arc<dyn IContentStore>,
}

impl ContentService {
    pub fn new(store: Arc<dyn IContentStore>) -> Self {
        Self { store }
    }

    pub fn retrieve(&self, slug: &str) -> Result<Option<String>, String> {
        let item = self.store.get_item(slug).map_err(|e| e.to_string())?;
        Ok(item.map(|i| i.title))
    }
}
```

---

## 5. Composition Root Wiring (`src/main.rs`)

Only the composition root (`src/main.rs`) instantiates concrete infrastructure adapters and passes them to core orchestrators:

```rust
// [LAYER: UI]
use heav3ns_press::core::ContentService;
use heav3ns_press::infrastructure::FileContentStore;
use std::sync::Arc;

fn main() {
    let store = Arc::new(FileContentStore::new(".heav3ns/storage"));
    let service = ContentService::new(store);
    // Wire up CLI or Axum server...
}
```

