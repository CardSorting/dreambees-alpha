// [LAYER: PLUMBING]
//! Poison-resilient synchronization primitives, striped lock pools, and bounded sliding-window rate limiters.
//!
//! Standard `std::sync::RwLock::read().unwrap()` and `.write().unwrap()` calls are a critical
//! reliability hazard in multi-tenant servers: if a single thread panics while holding a lock,
//! the lock becomes permanently poisoned and cascades panics across all subsequent tenant requests.
//!
//! `SharedState<T>` and `StripedLocks<N>` recover inner guards via `PoisonError::into_inner()`
//! while tracking poison recovery events for observability.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use parking_lot::{RwLock, RwLockReadGuard, RwLockWriteGuard};

/// Thread-safe, task-fair, poison-free wrapper around `Arc<parking_lot::RwLock<T>>`.
///
/// `parking_lot::RwLock` uses eventual writer-fair lock handoff (new readers queue behind
/// a waiting writer rather than barging ahead) and never poisons on thread panic.
#[derive(Debug)]
pub struct SharedState<T> {
    inner: Arc<RwLock<T>>,
}

impl<T: Default> Default for SharedState<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T> Clone for SharedState<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<T> SharedState<T> {
    pub fn new(value: T) -> Self {
        Self {
            inner: Arc::new(RwLock::new(value)),
        }
    }

    /// Acquires a shared read lock.
    pub fn read(&self) -> RwLockReadGuard<'_, T> {
        self.inner.read()
    }

    /// Acquires an exclusive write lock with task-fair writer handoff.
    pub fn write(&self) -> RwLockWriteGuard<'_, T> {
        self.inner.write()
    }

    /// `parking_lot::RwLock` does not poison on panic, so poison recoveries remain `0`.
    pub fn poison_recovery_count(&self) -> u64 {
        0
    }
}

/// Fixed-size, bounded-memory striped mutex table indexed by key FNV-1a hash.
#[derive(Debug)]
pub struct StripedLocks<const N: usize> {
    stripes: Vec<Mutex<()>>,
}

impl<const N: usize> Default for StripedLocks<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> StripedLocks<N> {
    pub fn new() -> Self {
        let count = N.max(1);
        let mut stripes = Vec::with_capacity(count);
        for _ in 0..count {
            stripes.push(Mutex::new(()));
        }
        Self { stripes }
    }

    fn stripe_index(&self, key: &str) -> usize {
        let mut h: u64 = 0xcbf29ce484222325;
        for &b in key.as_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        (h as usize) % self.stripes.len()
    }

    /// Acquires the stripe mutex for `key`, recovering automatically from poison.
    pub fn lock_key(&self, key: &str) -> MutexGuard<'_, ()> {
        let idx = self.stripe_index(key);
        self.stripes[idx]
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Debug, Clone)]
struct RateBucket {
    hits: VecDeque<(Instant, u32)>,
    total_cost: u32,
    window: Duration,
    last_seen: Instant,
}

#[derive(Debug, Default)]
struct LimiterState {
    buckets: HashMap<String, RateBucket>,
    last_sweep: Option<Instant>,
}

/// Bounded in-memory sliding-window rate limiter safe for long-running servers.
#[derive(Debug, Default)]
pub struct SlidingWindowRateLimiter {
    state: Mutex<LimiterState>,
}

impl SlidingWindowRateLimiter {
    const MAX_KEYS: usize = 16_384;
    const SWEEP_COOLDOWN: Duration = Duration::from_secs(5);

    pub fn new() -> Self {
        Self::default()
    }

    /// Records a unit-cost attempt for `key` if fewer than `max_requests` occurred within `window_secs`.
    /// Returns `Err(retry_after_secs)` when throttled.
    pub fn check_and_record(
        &self,
        key: &str,
        max_requests: u32,
        window_secs: u64,
    ) -> Result<(), u64> {
        self.check_and_record_cost(key, max_requests, window_secs, 1)
    }

    /// Cost-weighted sliding-window budget check. Expensive operations (e.g., Argon2id hashing,
    /// checkout/PaymentIntent, dynamic search) consume higher `cost` than cheap reads.
    /// Returns `Err(retry_after_secs)` when adding `cost` would exceed `max_requests`.
    pub fn check_and_record_cost(
        &self,
        key: &str,
        max_requests: u32,
        window_secs: u64,
        cost: u32,
    ) -> Result<(), u64> {
        if max_requests == 0 || window_secs == 0 || cost == 0 {
            return Ok(());
        }
        let effective_cost = cost.max(1);
        let now = Instant::now();
        let window = Duration::from_secs(window_secs);
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.buckets.len() >= Self::MAX_KEYS && !guard.buckets.contains_key(key) {
            let should_sweep = guard
                .last_sweep
                .is_none_or(|last| now.saturating_duration_since(last) >= Self::SWEEP_COOLDOWN);
            if should_sweep {
                guard.last_sweep = Some(now);
                guard.buckets.retain(|_, b| {
                    while let Some(&(ts, c)) = b.hits.front() {
                        if now.saturating_duration_since(ts) >= b.window {
                            b.hits.pop_front();
                            b.total_cost = b.total_cost.saturating_sub(c);
                        } else {
                            break;
                        }
                    }
                    b.total_cost > 0 && !b.hits.is_empty()
                });
            }
            if guard.buckets.len() >= Self::MAX_KEYS {
                // Evict the lowest-cost / oldest-idle probe bucket so key-spray attacks
                // cannot evict actively throttled attacker buckets.
                if let Some(evict) = guard
                    .buckets
                    .iter()
                    .min_by_key(|(_, b)| (b.total_cost, b.last_seen))
                    .map(|(k, _)| k.clone())
                {
                    guard.buckets.remove(&evict);
                }
            }
        }
        let entry = guard
            .buckets
            .entry(key.to_string())
            .or_insert_with(|| RateBucket {
                hits: VecDeque::new(),
                total_cost: 0,
                window,
                last_seen: now,
            });
        entry.window = entry.window.max(window);
        entry.last_seen = now;
        let active_window = entry.window;
        while let Some(&(ts, c)) = entry.hits.front() {
            if now.saturating_duration_since(ts) >= active_window {
                entry.hits.pop_front();
                entry.total_cost = entry.total_cost.saturating_sub(c);
            } else {
                break;
            }
        }
        if entry.total_cost.saturating_add(effective_cost) > max_requests {
            let oldest = entry.hits.front().map(|(t, _)| *t).unwrap_or(now);
            let elapsed = now.saturating_duration_since(oldest);
            let retry_after = active_window.saturating_sub(elapsed).as_secs().max(1);
            return Err(retry_after);
        }
        entry.hits.push_back((now, effective_cost));
        entry.total_cost = entry.total_cost.saturating_add(effective_cost);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_window_spray_does_not_erase_long_window_or_evict_saturated_attacker() {
        let limiter = SlidingWindowRateLimiter::new();
        let target_key = "auth:forgot_password:ip:203.0.113.9";
        for _ in 0..10 {
            assert!(limiter.check_and_record(target_key, 10, 900).is_ok());
        }
        assert!(limiter.check_and_record(target_key, 10, 900).is_err());

        // Spray beyond MAX_KEYS with 1-hit 60s keys.
        for i in 0..(SlidingWindowRateLimiter::MAX_KEYS + 128) {
            let spray_key = format!("auth:login:ip:198.51.100.{i}");
            assert!(limiter.check_and_record(&spray_key, 60, 60).is_ok());
        }

        // Target attacker bucket must still be present and throttled with 900s window intact.
        let err = limiter
            .check_and_record(target_key, 10, 900)
            .expect_err("saturated 900s bucket must survive key spray");
        assert!(err > 60, "expected ~900s retry_after, got {err}");
    }

    #[test]
    fn cost_weighted_budget_blocks_heavy_operations_faster() {
        let limiter = SlidingWindowRateLimiter::new();
        let key = "budget:ip:198.51.100.42";
        assert!(limiter.check_and_record_cost(key, 10, 60, 5).is_ok());
        assert!(limiter.check_and_record_cost(key, 10, 60, 5).is_ok());
        let err = limiter
            .check_and_record_cost(key, 10, 60, 5)
            .expect_err("third cost-5 call exceeds budget of 10");
        assert!((1..=60).contains(&err));
    }
}
