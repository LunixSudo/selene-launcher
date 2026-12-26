//! Keep one unconsumed plan per installation target. Looking ahead at other
//! selections never issues a ticket, and another instance cannot evict this one.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

const MAX_TARGETS: usize = 32;
const TTL: Duration = Duration::from_secs(120);
static NEXT_TICKET: AtomicU32 = AtomicU32::new(1);

struct Entry<T> {
    target: String,
    ticket: u32,
    at: Instant,
    plan: T,
}

pub(crate) struct PreviewSlot<T>(Mutex<VecDeque<Entry<T>>>);

impl<T> Default for PreviewSlot<T> {
    fn default() -> Self {
        Self(Mutex::new(VecDeque::new()))
    }
}

impl<T> PreviewSlot<T> {
    pub(crate) fn store(&self, target: &str, plan: T) -> u32 {
        let ticket = NEXT_TICKET.fetch_add(1, Ordering::Relaxed);
        let mut entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        entries.retain(|entry| entry.target != target && entry.at.elapsed() < TTL);
        if entries.len() >= MAX_TARGETS {
            entries.pop_front();
        }
        entries.push_back(Entry {
            target: target.to_owned(),
            ticket,
            at: Instant::now(),
            plan,
        });
        ticket
    }

    pub(crate) fn take(&self, ticket: u32, matches: impl FnOnce(&T) -> bool) -> Option<T> {
        let mut entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let index = entries.iter().position(|entry| entry.ticket == ticket)?;
        let entry = &entries[index];
        if entry.at.elapsed() >= TTL || !matches(&entry.plan) {
            return None;
        }
        entries.remove(index).map(|entry| entry.plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_current_ticket_for_the_right_target_can_consume_a_plan() {
        let slot = PreviewSlot::default();
        let old = slot.store("sky", "a");
        let current = slot.store("sky", "b");
        let other = slot.store("cave", "a");
        assert_eq!(slot.take(old, |_| true), None);
        assert_eq!(slot.take(current, |p| *p == "a"), None);
        assert_eq!(slot.take(current, |p| *p == "b"), Some("b"));
        assert_eq!(slot.take(current, |_| true), None);
        assert_eq!(slot.take(other, |_| true), Some("a"));
        let expired = slot.store("sky", "c");
        slot.0.lock().unwrap().back_mut().unwrap().at -= TTL;
        assert_eq!(slot.take(expired, |_| true), None);
    }
}
