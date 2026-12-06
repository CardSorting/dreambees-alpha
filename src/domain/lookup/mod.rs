// [LAYER: DOMAIN]
//! GALX Lookup domain barrel: pure types, Mage.space trace parser,
//! similarity kernel, and sharded JSONB framing.

pub mod jsonb;
pub mod mage_trace;
pub mod similarity;
pub mod types;

pub use jsonb::*;
pub use mage_trace::*;
pub use similarity::*;
pub use types::*;
