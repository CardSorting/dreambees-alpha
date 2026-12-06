// [LAYER: DOMAIN]
//! Domain layer barrel. Zero I/O, zero infrastructure/ui dependencies.

pub mod errors;
pub mod lookup;
pub mod store;

pub use errors::FabricError;
pub use lookup::*;
pub use store::*;
