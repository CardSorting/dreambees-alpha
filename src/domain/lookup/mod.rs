// [LAYER: DOMAIN]
//! GALX Lookup domain barrel: pure asset records, Mage.space trace parser,
//! and sharded JSONB framing. Re-exports `crate::domain::ml::*` for backward compatibility.

pub mod jsonb;
pub mod mage_trace;
pub mod types;

pub use crate::domain::ml::*;
pub use jsonb::*;
pub use mage_trace::*;
pub use types::*;
