// [LAYER: CORE]
//! Core application layer: autonomous engine, content service, self-healing, preservation, JoyRide cache, and BroccoliQueue.
//! Coordinates domain and infrastructure abstractions. Never imports ui.

pub mod content_service;
pub mod engine;
pub mod joyride;
pub mod preservation;
pub mod queue;
pub mod self_healing;

pub use self::content_service::ContentService;
pub use self::engine::AutonomousEngine;
pub use self::joyride::JoyRideCache;
pub use self::preservation::PreservationEngine;
pub use self::queue::BroccoliQueueEngine;
pub use self::self_healing::SelfHealingCoordinator;
