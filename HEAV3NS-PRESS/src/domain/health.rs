// [LAYER: DOMAIN]
//! Self-Observing Health and Operational Diagnostics.
//! Pure Domain module with 0% I/O.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::joyride::JoyRideStats;
use crate::domain::queue::QueueStats;
use crate::plumbing::time::now_utc;

/// Three-tier operational health state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HealthState {
    /// System is fully functional; all invariants satisfied.
    #[default]
    Green,
    /// Non-fatal anomaly detected (e.g. low disk, quarantine active, unverified repair).
    Degraded,
    /// Critical failure preventing safe autonomous writes (e.g. disk exhaustion, unrecoverable corruption).
    Critical,
}

/// An individual health check assessment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthCheckResult {
    pub name: String,
    pub healthy: bool,
    pub message: String,
    pub timestamp: DateTime<Utc>,
}

/// Consolidated system diagnostics and metrics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemDiagnostics {
    pub state: HealthState,
    pub uptime_seconds: u64,
    pub checks: Vec<HealthCheckResult>,
    pub total_items: usize,
    pub published_items: usize,
    pub quarantined_items: usize,
    pub cas_blobs: usize,
    pub total_storage_bytes: u64,
    pub autonomous_ticks_total: u64,
    pub last_tick_at: Option<DateTime<Utc>>,
    pub last_backup_at: Option<DateTime<Utc>>,
    pub active_alerts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_stats: Option<JoyRideStats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue_stats: Option<QueueStats>,
}

impl SystemDiagnostics {
    pub fn new(uptime_seconds: u64) -> Self {
        Self {
            state: HealthState::Green,
            uptime_seconds,
            checks: Vec::new(),
            total_items: 0,
            published_items: 0,
            quarantined_items: 0,
            cas_blobs: 0,
            total_storage_bytes: 0,
            autonomous_ticks_total: 0,
            last_tick_at: None,
            last_backup_at: None,
            active_alerts: Vec::new(),
            cache_stats: None,
            queue_stats: None,
        }
    }

    /// Evaluates aggregate health from individual checks and alert triggers.
    pub fn recalculate_state(&mut self) {
        if self.checks.iter().any(|c| {
            !c.healthy
                && (c.name == "filesystem_write"
                    || c.name == "storage_write"
                    || c.name == "disk_headroom")
        }) {
            self.state = HealthState::Critical;
        } else if self.quarantined_items > 0
            || self.checks.iter().any(|c| !c.healthy)
            || !self.active_alerts.is_empty()
        {
            self.state = HealthState::Degraded;
        } else {
            self.state = HealthState::Green;
        }
    }

    /// Adds a check result.
    pub fn record_check(&mut self, name: &str, healthy: bool, message: &str) {
        self.checks.retain(|c| c.name != name);
        self.checks.push(HealthCheckResult {
            name: name.to_string(),
            healthy,
            message: message.to_string(),
            timestamp: now_utc(),
        });
        self.recalculate_state();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_health_recalculate_critical_on_unwritable() {
        let mut diag = SystemDiagnostics::new(100);
        diag.record_check("filesystem_write", false, "Write failure");
        assert_eq!(diag.state, HealthState::Critical);
    }

    #[test]
    fn test_health_degraded_on_quarantine() {
        let mut diag = SystemDiagnostics::new(100);
        diag.record_check("filesystem_write", true, "OK");
        diag.quarantined_items = 1;
        diag.recalculate_state();
        assert_eq!(diag.state, HealthState::Degraded);
    }
}
