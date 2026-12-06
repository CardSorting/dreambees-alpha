// [LAYER: CORE]
//! Dreambees Omega library root.

pub mod api;
pub mod core;
pub mod domain;
pub mod infrastructure;
pub mod ledger;
pub mod plumbing;
pub mod storage;
pub mod ui;

use std::path::Path;

use core::{GalxLookupKernel, StoreService};
use domain::FabricError;
use infrastructure::PressBridge;
use ledger::D1Ledger;
use storage::R2ObjectStore;

pub fn build_store_service(data_dir: Option<&Path>) -> Result<StoreService, FabricError> {
    let (ledger, r2) = if let Some(dir) = data_dir {
        (
            D1Ledger::open(dir.join("d1"))?,
            R2ObjectStore::open(dir.join("r2"))?,
        )
    } else {
        (D1Ledger::new(), R2ObjectStore::new())
    };
    let press = PressBridge::new(r2.clone());
    let service = StoreService::new(ledger, r2, press);
    service.seed_defaults_if_empty()?;
    Ok(service)
}

pub fn build_lookup_kernel(data_dir: Option<&Path>) -> Result<GalxLookupKernel, FabricError> {
    let (ledger, r2) = if let Some(dir) = data_dir {
        (
            D1Ledger::open(dir.join("d1"))?,
            R2ObjectStore::open(dir.join("r2"))?,
        )
    } else {
        (D1Ledger::new(), R2ObjectStore::new())
    };
    let kernel = GalxLookupKernel::new(ledger, r2);
    kernel.seed_default_asset_if_empty()?;
    Ok(kernel)
}
