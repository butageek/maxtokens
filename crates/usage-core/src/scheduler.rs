//! Background polling: one std thread per provider, each on its own interval,
//! publishing into a per-provider cache that keeps the last good reading when
//! a refresh fails.
//!
//! ```text
//! Scheduler::start(vec![Job { provider, interval }])
//!     .readings()   // Vec<Usage>, one per provider, in job order
//!     .refresh()    // nudge every thread to fetch now
//!     .stop()       // also runs on drop
//! ```

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::error::{Error, Result};
use crate::model::Usage;
use crate::provider::Provider;
use crate::providers::Job;

/// Last reading per provider id.
#[derive(Debug, Default)]
pub struct Readings {
    latest: HashMap<String, Usage>,
}

impl Readings {
    pub fn new() -> Readings {
        Readings::default()
    }

    /// Stores a reading. A failed refresh (`error` set) keeps the previous
    /// windows, `fetched_at` and plan so the UI can show them as stale.
    pub fn apply(&mut self, usage: Usage) {
        let merged = merge(self.latest.get(usage.provider_id()), usage);
        self.latest.insert(merged.provider_id().to_string(), merged);
    }

    pub fn get(&self, provider_id: &str) -> Option<&Usage> {
        self.latest.get(provider_id)
    }

    pub fn len(&self) -> usize {
        self.latest.len()
    }

    pub fn is_empty(&self) -> bool {
        self.latest.is_empty()
    }
}

/// The merge rule shared by the scheduler and the one-shot CLI path.
pub fn merge(previous: Option<&Usage>, mut next: Usage) -> Usage {
    if next.error.is_some() {
        if let Some(prev) = previous {
            next.windows = prev.windows.clone();
            next.fetched_at = prev.fetched_at;
            next.plan = prev.plan.clone();
        }
    }
    next
}

struct Slot {
    provider: Box<dyn Provider>,
    interval: Duration,
    latest: Mutex<Usage>,
    /// Bumped by `refresh()`; a thread that sees it change fetches immediately.
    generation: Mutex<u64>,
    wake: Condvar,
    stop: AtomicBool,
}

impl Slot {
    fn new(provider: Box<dyn Provider>, interval: Duration) -> Slot {
        let latest = Usage::empty(
            crate::model::Provider::from_id(provider.id()).expect("known id"),
            interval,
        );
        Slot {
            provider,
            interval,
            latest: Mutex::new(latest),
            generation: Mutex::new(0),
            wake: Condvar::new(),
            stop: AtomicBool::new(false),
        }
    }

    fn run(&self) {
        loop {
            let usage = self.provider.read(self.interval);
            {
                let mut latest = self.latest.lock().unwrap_or_else(|e| e.into_inner());
                let next = merge(Some(&latest), usage);
                *latest = next;
            }
            if !self.sleep_until_due() {
                return;
            }
        }
    }

    /// Waits for the next due time, a refresh, or stop. Returns `false` on stop.
    fn sleep_until_due(&self) -> bool {
        let deadline = Instant::now() + self.interval;
        let mut generation = self.generation.lock().unwrap_or_else(|e| e.into_inner());
        let seen = *generation;
        loop {
            if self.stop.load(Ordering::Acquire) {
                return false;
            }
            let now = Instant::now();
            if now >= deadline || *generation != seen {
                return true;
            }
            let (guard, _) = self
                .wake
                .wait_timeout(generation, deadline - now)
                .unwrap_or_else(|e| e.into_inner());
            generation = guard;
        }
    }

    fn refresh(&self) {
        *self.generation.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        self.wake.notify_all();
    }

    fn request_stop(&self) {
        self.stop.store(true, Ordering::Release);
        self.wake.notify_all();
    }

    fn has_result(&self) -> bool {
        let latest = self.latest.lock().unwrap_or_else(|e| e.into_inner());
        latest.fetched_at.is_some() || latest.error.is_some()
    }
}

pub struct Scheduler {
    slots: Vec<Arc<Slot>>,
    threads: Vec<JoinHandle<()>>,
}

impl Scheduler {
    /// Spawns the threads; each fetches immediately, then every `interval`.
    pub fn start(jobs: Vec<Job>) -> Result<Scheduler> {
        let mut slots = Vec::with_capacity(jobs.len());
        let mut threads = Vec::with_capacity(jobs.len());
        for job in jobs {
            let slot = Arc::new(Slot::new(job.provider, job.interval));
            let spawned = {
                let slot = Arc::clone(&slot);
                let name = format!("maxtokens-{}", slot.provider.id());
                std::thread::Builder::new()
                    .name(name)
                    .spawn(move || slot.run())
                    .map_err(|e| Error::io("spawning a poll thread", e))?
            };
            slots.push(slot);
            threads.push(spawned);
        }
        Ok(Scheduler { slots, threads })
    }

    /// The latest reading of every provider, in the order they were started.
    pub fn readings(&self) -> Vec<Usage> {
        self.slots
            .iter()
            .map(|slot| {
                slot.latest
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
            })
            .collect()
    }

    /// Asks every provider to fetch now (the next poll is still a full
    /// interval after that fetch).
    pub fn refresh(&self) {
        for slot in &self.slots {
            slot.refresh();
        }
    }

    /// Blocks until every provider has produced a first result (success or
    /// error) or `timeout` passes. Returns whether all had.
    pub fn wait_first_round(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if self.slots.iter().all(|slot| slot.has_result()) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Signals every thread to exit. Joining happens on drop.
    pub fn stop(&self) {
        for slot in &self.slots {
            slot.request_stop();
        }
    }
}

impl Drop for Scheduler {
    fn drop(&mut self) {
        self.stop();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::model::{Provider as ProviderKind, QuotaWindow, Scope};
    use std::sync::atomic::AtomicUsize;

    /// Counts its calls and reports the count as the used percent; fails
    /// from `fail_from`-th call on when set.
    pub struct Counting {
        pub calls: Arc<AtomicUsize>,
        pub fail_from: Option<usize>,
    }

    impl Provider for Counting {
        fn id(&self) -> &str {
            "zai"
        }
        fn usage(&self) -> Result<Vec<QuotaWindow>> {
            let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
            if self.fail_from.is_some_and(|f| n >= f) {
                return Err(Error::Other(format!("boom #{n}")));
            }
            Ok(vec![QuotaWindow::new(
                "five-hour",
                "5-hour",
                n as f64,
                Scope::Shared,
            )])
        }
    }

    fn job(calls: Arc<AtomicUsize>, fail_from: Option<usize>, interval: Duration) -> Job {
        Job {
            provider: Box::new(Counting { calls, fail_from }),
            interval,
        }
    }

    fn wait_until(timeout: Duration, mut condition: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if condition() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        condition()
    }

    #[test]
    fn polls_on_the_interval_and_keeps_the_latest() {
        let calls = Arc::new(AtomicUsize::new(0));
        let scheduler =
            Scheduler::start(vec![job(calls.clone(), None, Duration::from_millis(30))]).unwrap();
        assert!(scheduler.wait_first_round(Duration::from_secs(2)));
        assert!(
            wait_until(Duration::from_secs(2), || calls.load(Ordering::SeqCst) >= 3),
            "at least 3 fetches"
        );
        let readings = scheduler.readings();
        assert_eq!(readings.len(), 1);
        assert_eq!(readings[0].provider_id(), "zai");
        assert_eq!(
            readings[0].windows[0].used_percent as usize,
            calls.load(Ordering::SeqCst)
        );
        assert!(readings[0].error.is_none());
    }

    #[test]
    fn refresh_fetches_immediately_and_stop_ends_the_thread() {
        let calls = Arc::new(AtomicUsize::new(0));
        let scheduler =
            Scheduler::start(vec![job(calls.clone(), None, Duration::from_secs(3600))]).unwrap();
        assert!(scheduler.wait_first_round(Duration::from_secs(2)));
        let before = calls.load(Ordering::SeqCst);
        scheduler.refresh();
        assert!(
            wait_until(Duration::from_secs(2), || calls.load(Ordering::SeqCst)
                > before),
            "refresh wakes the thread"
        );
        let after_refresh = calls.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            after_refresh,
            "no extra fetch before the hour is up"
        );

        scheduler.stop();
        let threads: Vec<_> = scheduler.threads.iter().collect();
        assert!(
            threads[0].is_finished()
                || wait_until(Duration::from_secs(2), || threads[0].is_finished()),
            "thread exits on stop"
        );
    }

    #[test]
    fn failures_keep_the_last_good_reading() {
        let calls = Arc::new(AtomicUsize::new(0));
        let scheduler =
            Scheduler::start(vec![job(calls.clone(), Some(2), Duration::from_millis(20))]).unwrap();
        assert!(wait_until(Duration::from_secs(2), || calls
            .load(Ordering::SeqCst)
            >= 3));
        let u = &scheduler.readings()[0];
        assert_eq!(u.windows.len(), 1, "the first (good) reading is kept");
        assert_eq!(u.windows[0].used_percent, 1.0);
        assert!(u.fetched_at.is_some());
        assert!(
            u.error.as_deref().unwrap().contains("boom"),
            "{:?}",
            u.error
        );
    }

    #[test]
    fn merge_rules() {
        let good = Usage {
            windows: vec![QuotaWindow::new("weekly", "Weekly", 10.0, Scope::Shared)],
            fetched_at: Some(chrono::Utc::now()),
            plan: Some("Pro".into()),
            ..Usage::empty(ProviderKind::Zai, Duration::from_secs(60))
        };
        let failed = Usage {
            error: Some("x".into()),
            ..Usage::empty(ProviderKind::Zai, Duration::from_secs(60))
        };
        let merged = merge(Some(&good), failed);
        assert_eq!(merged.windows, good.windows);
        assert_eq!(merged.fetched_at, good.fetched_at);
        assert_eq!(merged.plan.as_deref(), Some("Pro"));
        assert_eq!(merged.error.as_deref(), Some("x"));

        let first_failure = merge(
            None,
            Usage {
                error: Some("x".into()),
                ..Usage::empty(ProviderKind::Zai, Duration::from_secs(60))
            },
        );
        assert!(first_failure.windows.is_empty() && first_failure.fetched_at.is_none());

        let fresh = Usage {
            windows: vec![],
            ..Usage::empty(ProviderKind::Zai, Duration::from_secs(60))
        };
        assert!(
            merge(Some(&good), fresh).windows.is_empty(),
            "a success replaces the reading"
        );
    }

    #[test]
    fn readings_cache_by_provider_id() {
        let mut cache = Readings::new();
        assert!(cache.is_empty());
        let good = Usage {
            windows: vec![QuotaWindow::new("weekly", "Weekly", 10.0, Scope::Shared)],
            ..Usage::empty(ProviderKind::Zai, Duration::from_secs(60))
        };
        cache.apply(good);
        cache.apply(Usage {
            error: Some("down".into()),
            ..Usage::empty(ProviderKind::Zai, Duration::from_secs(60))
        });
        assert_eq!(cache.len(), 1);
        let u = cache.get("zai").unwrap();
        assert_eq!(u.windows.len(), 1);
        assert_eq!(u.error.as_deref(), Some("down"));
    }

    #[test]
    fn drop_stops_without_hanging() {
        let calls = Arc::new(AtomicUsize::new(0));
        let scheduler =
            Scheduler::start(vec![job(calls, None, Duration::from_secs(3600))]).unwrap();
        let done = std::thread::spawn(move || drop(scheduler));
        assert!(done.join().is_ok(), "drop returns promptly");
    }
}
