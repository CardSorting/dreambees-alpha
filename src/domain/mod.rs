// [LAYER: DOMAIN]
//! Domain layer barrel. Zero I/O, zero infrastructure/ui dependencies.

pub mod capability;
pub mod errors;
pub mod lookup;
pub mod ml;
pub mod store;

pub use capability::{
    AlphaCacheStats, AlphaCapabilityLane, CapabilityAdmissionError, CapabilityLanePolicy,
    CapabilityLaneSnapshot, IAlphaCapabilityAdapter,
};
pub use errors::FabricError;
pub use lookup::{jsonb::*, mage_trace::*, types::*};
pub use ml::*;
pub use store::*;
