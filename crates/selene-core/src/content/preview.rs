//! Only the next write needs a cached plan. Other selections can inspect
//! dependencies concurrently without replacing the plan in this slot.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

const TTL: Duration = Duration::from_secs(120);
static NEXT_TICKET: AtomicU32 = AtomicU32::new(1);

struct Entry<T> {
    ticket: u32,
    at: Instant,
    plan: T,
}

pub(crate) struct PreviewSlot<T>(Mutex<Option<Entry<T>>>);

impl<T> Default for PreviewSlot<T> {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

impl<T> PreviewSlot<T> {
    pub(crate) fn store(&self, plan: T) -> u32 {
        let ticket = NEXT_TICKET.fetch_add(1, Ordering::Relaxed);
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(Entry {
            ticket,
            at: Instant::now(),
            plan,
        });
        ticket
    }

    pub(crate) fn take(&self, ticket: u32, matches: impl FnOnce(&T) -> bool) -> Option<T> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take_if(|entry| {
                entry.ticket == ticket && entry.at.elapsed() < TTL && matches(&entry.plan)
            })
            .map(|entry| entry.plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_current_ticket_for_the_right_target_can_consume_a_plan() {
        let slot = PreviewSlot::default();
        let old = slot.store("a");
        let current = slot.store("b");
        assert_eq!(slot.take(old, |_| true), None);
        assert_eq!(slot.take(current, |p| *p == "a"), None);
        assert_eq!(slot.take(current, |p| *p == "b"), Some("b"));
        assert_eq!(slot.take(current, |_| true), None);
        let expired = slot.store("c");
        slot.0.lock().unwrap().as_mut().unwrap().at -= TTL;
        assert_eq!(slot.take(expired, |_| true), None);
    }
}
