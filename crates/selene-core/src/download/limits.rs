//! Shared by foreground jobs, background jobs and standalone runtime downloads.

use std::sync::Mutex;
use std::time::Duration;

use tokio::sync::{Mutex as AsyncMutex, Notify};
use tokio::time::Instant;

pub(super) static CONNECTIONS: Connections = Connections::new();
pub(super) static BANDWIDTH: Bandwidth = Bandwidth::new();

pub(super) struct Connections {
    state: Mutex<Count>,
    changed: Notify,
}

struct Count {
    active: usize,
    limit: Option<usize>,
}

impl Connections {
    const fn new() -> Self {
        Self {
            state: Mutex::new(Count {
                active: 0,
                limit: None,
            }),
            changed: Notify::const_new(),
        }
    }

    pub(super) fn set_limit(&self, limit: Option<usize>) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let limit = limit.filter(|&value| value != 0);
        if state.limit != limit {
            state.limit = limit;
            self.changed.notify_waiters();
        }
    }

    pub(super) async fn acquire(&self) -> Connection<'_> {
        loop {
            let changed = self.changed.notified();
            {
                let mut state = self
                    .state
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if state.limit.is_none_or(|limit| state.active < limit) {
                    state.active += 1;
                    return Connection(self);
                }
            }
            changed.await;
        }
    }
}

pub(super) struct Connection<'a>(&'a Connections);

impl Drop for Connection<'_> {
    fn drop(&mut self) {
        let mut state = self
            .0
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.active -= 1;
        if state.limit.is_some() {
            self.0.changed.notify_waiters();
        }
    }
}

pub(super) struct Bandwidth {
    schedule: Mutex<Schedule>,
    turn: AsyncMutex<()>,
    changed: Notify,
}

struct Schedule {
    bytes_per_second: u64,
    next: Option<Instant>,
}

impl Bandwidth {
    const fn new() -> Self {
        Self {
            schedule: Mutex::new(Schedule {
                bytes_per_second: 0,
                next: None,
            }),
            turn: AsyncMutex::const_new(()),
            changed: Notify::const_new(),
        }
    }

    fn schedule(&self) -> std::sync::MutexGuard<'_, Schedule> {
        self.schedule
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(super) fn set_limit(&self, rate: Option<u64>) {
        let mut schedule = self.schedule();
        let rate = rate.unwrap_or_default();
        if rate != schedule.bytes_per_second {
            schedule.bytes_per_second = rate;
            schedule.next = None;
            self.changed.notify_waiters();
        }
    }

    pub(super) fn limited(&self) -> bool {
        self.schedule().bytes_per_second != 0
    }

    /// The front of the queue reserves time only when it actually proceeds. Cancelling a
    /// waiting download therefore cannot delay the next one.
    pub(super) async fn throttle(&self, bytes: usize) {
        if self.schedule().bytes_per_second == 0 || bytes == 0 {
            return;
        }
        let _turn = self.turn.lock().await;
        loop {
            let changed = self.changed.notified();
            let Some(deadline) = self.try_charge(bytes) else {
                return;
            };
            tokio::select! {
                () = changed => {}
                () = tokio::time::sleep_until(deadline) => {}
            }
        }
    }

    fn try_charge(&self, bytes: usize) -> Option<Instant> {
        let mut schedule = self.schedule();
        let rate = schedule.bytes_per_second;
        if rate == 0 {
            return None;
        }
        let now = Instant::now();
        if let Some(deadline) = schedule.next.filter(|&next| next > now) {
            return Some(deadline);
        }
        let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
        let nanos = bytes.saturating_mul(1_000_000_000) / rate;
        schedule.next = Some(now + Duration::from_nanos(nanos));
        None
    }
}

#[cfg(test)]
mod tests {
    use futures_util::poll;

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn applies_the_connection_cap_across_batches_and_wakes_on_change() {
        let connections = Connections::new();
        let active = connections.acquire().await;
        connections.set_limit(Some(1));
        let waiting = connections.acquire();
        tokio::pin!(waiting);
        assert!(poll!(&mut waiting).is_pending());
        connections.set_limit(Some(2));
        let second = waiting.await;
        let next = connections.acquire();
        tokio::pin!(next);
        assert!(poll!(&mut next).is_pending());
        drop(active);
        assert!(poll!(&mut next).is_ready());
        drop(second);
    }

    #[tokio::test(start_paused = true)]
    async fn a_cancelled_waiter_does_not_consume_bandwidth() {
        let speed = Bandwidth::new();
        speed.set_limit(Some(1_000));
        let before = Instant::now();
        speed.throttle(1_000).await;
        {
            let cancelled = speed.throttle(50_000);
            tokio::pin!(cancelled);
            assert!(poll!(&mut cancelled).is_pending());
        }
        speed.set_limit(Some(1_000));
        speed.throttle(1_000).await;
        assert_eq!(before.elapsed(), Duration::from_secs(1));
    }

    #[tokio::test(start_paused = true)]
    async fn changing_the_speed_limit_releases_downloads_already_waiting() {
        let speed = Bandwidth::new();
        speed.set_limit(Some(100));
        let before = Instant::now();
        speed.throttle(1_000).await;
        let slow = speed.throttle(1_000);
        tokio::pin!(slow);
        assert!(poll!(&mut slow).is_pending());
        speed.set_limit(Some(10_000));
        slow.await;
        let faster = speed.throttle(1_000);
        tokio::pin!(faster);
        assert!(poll!(&mut faster).is_pending());
        speed.set_limit(None);
        faster.await;
        assert_eq!(before.elapsed(), Duration::ZERO);
    }
}
