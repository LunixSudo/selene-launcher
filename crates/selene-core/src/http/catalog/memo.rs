//! Share short-lived remote lookups across a burst of catalog clicks. Disk
//! inventories, write tickets, confirmations and errors are never memoized.
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::OnceCell;

use crate::Result;

const CAPACITY: usize = 64;
const LIFETIME: Duration = Duration::from_secs(45);

#[derive(Debug)]
struct Entry<K, V> {
    key: K,
    started: Instant,
    value: Arc<OnceCell<V>>,
}

#[derive(Debug)]
pub(crate) struct CatalogMemo<K, V>(Mutex<VecDeque<Entry<K, V>>>);

impl<K, V> Default for CatalogMemo<K, V> {
    fn default() -> Self {
        Self(Mutex::new(VecDeque::new()))
    }
}

impl<K: Eq, V: Clone> CatalogMemo<K, V> {
    fn slot(&self, key: K) -> Arc<OnceCell<V>> {
        let mut entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        while entries
            .front()
            .is_some_and(|e| e.started.elapsed() >= LIFETIME)
        {
            entries.pop_front();
        }
        if let Some(entry) = entries.iter().find(|e| e.key == key) {
            return entry.value.clone();
        }
        if entries.len() >= CAPACITY {
            entries.pop_front();
        }
        let value = Arc::new(OnceCell::new());
        entries.push_back(Entry {
            key,
            started: Instant::now(),
            value: value.clone(),
        });
        value
    }

    pub(crate) async fn get<F: Future<Output = Result<V>>>(
        &self,
        key: K,
        load: impl FnOnce() -> F,
    ) -> Result<V> {
        self.slot(key).get_or_try_init(load).await.cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn concurrent_callers_share_only_successful_fresh_lookups() {
        let memo = CatalogMemo::default();
        let calls = AtomicUsize::new(0);
        let load = || async {
            calls.fetch_add(1, Ordering::Relaxed);
            tokio::task::yield_now().await;
            Ok(7)
        };
        assert!(
            memo.get(0, || async { Err(Error::NoCompatibleVersion) })
                .await
                .is_err()
        );
        let (a, b, c) = tokio::join!(memo.get(0, load), memo.get(0, load), memo.get(1, load));
        assert_eq!((a.unwrap(), b.unwrap(), c.unwrap()), (7, 7, 7));
        assert_eq!(calls.load(Ordering::Relaxed), 2);
        memo.0.lock().unwrap().front_mut().unwrap().started -= LIFETIME;
        assert_eq!(memo.get(0, || async { Ok(8) }).await.unwrap(), 8);
        // Entries 0 and 1 already exist. Fill every slot with a new key.
        for id in 2..CAPACITY + 2 {
            memo.get(id, load).await.unwrap();
        }
        assert_eq!(memo.0.lock().unwrap().len(), CAPACITY);
        assert_eq!(memo.get(0, || async { Ok(9) }).await.unwrap(), 9);
    }
}
