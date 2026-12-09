// [LAYER: CORE]
//! Per-lane bulkhead admission controller backed by Tokio semaphores and panic-safe RAII permits.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::domain::{
    AlphaCapabilityLane, CapabilityAdmissionError, CapabilityLanePolicy, CapabilityLaneSnapshot,
};

struct BulkheadMetrics {
    in_flight: AtomicUsize,
    peak_in_flight: AtomicUsize,
    admitted_total: AtomicU64,
    shed_total: AtomicU64,
    max_wait_ms: AtomicU64,
}

impl BulkheadMetrics {
    fn new() -> Self {
        Self {
            in_flight: AtomicUsize::new(0),
            peak_in_flight: AtomicUsize::new(0),
            admitted_total: AtomicU64::new(0),
            shed_total: AtomicU64::new(0),
            max_wait_ms: AtomicU64::new(0),
        }
    }

    fn record_acquire(&self, wait_ms: u64) {
        let current = self.in_flight.fetch_add(1, Ordering::AcqRel) + 1;
        self.admitted_total.fetch_add(1, Ordering::Relaxed);
        let mut peak = self.peak_in_flight.load(Ordering::Relaxed);
        while current > peak {
            match self.peak_in_flight.compare_exchange_weak(
                peak,
                current,
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => peak = actual,
            }
        }
        let mut max_w = self.max_wait_ms.load(Ordering::Relaxed);
        while wait_ms > max_w {
            match self.max_wait_ms.compare_exchange_weak(
                max_w,
                wait_ms,
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => max_w = actual,
            }
        }
    }

    fn record_release(&self) {
        self.in_flight.fetch_sub(1, Ordering::AcqRel);
    }

    fn record_shed(&self) {
        self.shed_total.fetch_add(1, Ordering::Relaxed);
    }
}

/// Panic-safe RAII permit releasing both the semaphore slot and in-flight counter on Drop.
pub struct CapabilityPermit {
    lane: AlphaCapabilityLane,
    _permit: OwnedSemaphorePermit,
    metrics: Arc<BulkheadMetrics>,
}

impl CapabilityPermit {
    pub fn lane(&self) -> AlphaCapabilityLane {
        self.lane
    }
}

impl Drop for CapabilityPermit {
    fn drop(&mut self) {
        self.metrics.record_release();
    }
}

/// Isolated admission controller for a single `AlphaCapabilityLane`.
pub struct CapabilityBulkhead {
    lane: AlphaCapabilityLane,
    policy: CapabilityLanePolicy,
    sem: Arc<Semaphore>,
    metrics: Arc<BulkheadMetrics>,
}

impl CapabilityBulkhead {
    pub fn new(lane: AlphaCapabilityLane, policy: CapabilityLanePolicy) -> Self {
        let cap = policy.max_in_flight.max(1);
        Self {
            lane,
            policy: CapabilityLanePolicy {
                max_in_flight: cap,
                ..policy
            },
            sem: Arc::new(Semaphore::new(cap)),
            metrics: Arc::new(BulkheadMetrics::new()),
        }
    }

    pub fn policy(&self) -> CapabilityLanePolicy {
        self.policy
    }

    pub fn try_acquire(&self) -> Result<CapabilityPermit, CapabilityAdmissionError> {
        match Arc::clone(&self.sem).try_acquire_owned() {
            Ok(permit) => {
                self.metrics.record_acquire(0);
                Ok(CapabilityPermit {
                    lane: self.lane,
                    _permit: permit,
                    metrics: Arc::clone(&self.metrics),
                })
            }
            Err(_) => {
                self.metrics.record_shed();
                Err(CapabilityAdmissionError::LaneSaturated {
                    lane: self.lane,
                    max_in_flight: self.policy.max_in_flight,
                    retry_after_ms: self.policy.retry_after_ms,
                })
            }
        }
    }

    pub async fn acquire(&self) -> Result<CapabilityPermit, CapabilityAdmissionError> {
        if let Ok(permit) = Arc::clone(&self.sem).try_acquire_owned() {
            self.metrics.record_acquire(0);
            return Ok(CapabilityPermit {
                lane: self.lane,
                _permit: permit,
                metrics: Arc::clone(&self.metrics),
            });
        }
        if self.policy.queue_wait_ms == 0 {
            self.metrics.record_shed();
            return Err(CapabilityAdmissionError::LaneSaturated {
                lane: self.lane,
                max_in_flight: self.policy.max_in_flight,
                retry_after_ms: self.policy.retry_after_ms,
            });
        }
        let started = Instant::now();
        let wait = Duration::from_millis(self.policy.queue_wait_ms);
        match tokio::time::timeout(wait, Arc::clone(&self.sem).acquire_owned()).await {
            Ok(Ok(permit)) => {
                let waited = started.elapsed().as_millis() as u64;
                self.metrics.record_acquire(waited);
                Ok(CapabilityPermit {
                    lane: self.lane,
                    _permit: permit,
                    metrics: Arc::clone(&self.metrics),
                })
            }
            Ok(Err(_)) => {
                self.metrics.record_shed();
                Err(CapabilityAdmissionError::Closed { lane: self.lane })
            }
            Err(_) => {
                self.metrics.record_shed();
                Err(CapabilityAdmissionError::QueueTimeout {
                    lane: self.lane,
                    waited_ms: started.elapsed().as_millis() as u64,
                    retry_after_ms: self.policy.retry_after_ms,
                })
            }
        }
    }

    pub fn snapshot(&self) -> CapabilityLaneSnapshot {
        CapabilityLaneSnapshot {
            lane: self.lane,
            max_in_flight: self.policy.max_in_flight,
            in_flight: self.metrics.in_flight.load(Ordering::Acquire),
            peak_in_flight: self.metrics.peak_in_flight.load(Ordering::Acquire),
            admitted_total: self.metrics.admitted_total.load(Ordering::Relaxed),
            shed_total: self.metrics.shed_total.load(Ordering::Relaxed),
            max_wait_ms: self.metrics.max_wait_ms.load(Ordering::Relaxed),
        }
    }
}
