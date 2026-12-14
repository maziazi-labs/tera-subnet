//! The answer cache of the miner (Dokumentasi.md sections 3.3 and 6.8).
//!
//! Every validator that asks this miner in the same round receives the same answer, so the
//! validators do not disagree on the weight of the miner. The cache is keyed by the task and
//! the round, and an answer that is in flight is computed once: the second validator of the
//! round waits for the answer of the first one instead of asking the strategy again.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use tera_core::wire::Solution;
use tokio::sync::OnceCell;

use crate::strategy::StrategyError;

/// A future that is boxed, so that the cache can hold the answer of any strategy.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The most answers the cache keeps.
const MAX_ENTRIES: usize = 256;

/// The key of one answer: the task and the round.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CacheKey {
    /// The task of the round.
    pub task_id: String,
    /// The round of the task.
    pub round_id: u64,
}

/// The answer of one round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// The solution of the round.
    pub solution: Solution,
    /// The note the strategy attached to the answer.
    pub note: Option<String>,
}

/// One entry of the cache.
#[derive(Debug)]
struct Entry {
    /// The answer of the round, once it is computed.
    answer: OnceCell<Result<Answer, StrategyError>>,
}

/// The cache of the answers of the miner.
///
/// The cache is a map of the rounds to their answers, with the answers that are in flight
/// computed once. A failure is not kept: the next request of the round tries again.
#[derive(Debug, Default)]
pub struct AnswerCache {
    /// The answers of the rounds, by key.
    entries: Mutex<HashMap<CacheKey, Arc<Entry>>>,
    /// The keys in the order they entered the cache, for the eviction.
    order: Mutex<VecDeque<CacheKey>>,
}

impl AnswerCache {
    /// The empty cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The answer of the key, computed once.
    ///
    /// The first caller of a round computes the answer; the others wait for it. A failure is
    /// not kept, so the next request of the round tries again.
    ///
    /// # Errors
    ///
    /// Returns [`StrategyError`] when the strategy cannot answer the request.
    pub async fn get_or_compute(
        &self,
        key: CacheKey,
        compute: impl FnOnce() -> BoxFuture<'static, Result<Answer, StrategyError>>,
    ) -> Result<Answer, StrategyError> {
        let entry = self.entry(&key);
        let outcome = entry.answer.get_or_init(compute).await.clone();
        match outcome {
            Ok(answer) => Ok(answer),
            Err(error) => {
                self.forget(&key);
                Err(error)
            }
        }
    }

    /// The entry of the key, created when the key is new.
    fn entry(&self, key: &CacheKey) -> Arc<Entry> {
        let mut entries = self
            .entries
            .lock()
            .expect("the lock of the cache is not poisoned");
        let mut order = self
            .order
            .lock()
            .expect("the lock of the cache is not poisoned");
        if let Some(entry) = entries.get(key) {
            return Arc::clone(entry);
        }
        let entry = Arc::new(Entry {
            answer: OnceCell::new(),
        });
        entries.insert(key.clone(), Arc::clone(&entry));
        order.push_back(key.clone());
        drop(order);
        drop(entries);
        self.evict();
        entry
    }

    /// The number of answers the cache holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries
            .lock()
            .expect("the lock of the cache is not poisoned")
            .len()
    }

    /// Whether the cache holds no answer.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Drop the oldest answers until the cache fits its bound.
    ///
    /// An answer that is in flight is never dropped: the validators of the round must keep
    /// the same answer, whatever the size of the cache.
    fn evict(&self) {
        let mut entries = self
            .entries
            .lock()
            .expect("the lock of the cache is not poisoned");
        let mut order = self
            .order
            .lock()
            .expect("the lock of the cache is not poisoned");
        while entries.len() > MAX_ENTRIES {
            let Some(victim) = order.iter().find(|key| {
                entries
                    .get(*key)
                    .is_some_and(|entry| entry.answer.get().is_some())
            }) else {
                break;
            };
            let victim = victim.clone();
            entries.remove(&victim);
            order.retain(|held| held != &victim);
        }
    }

    /// Forget the answer of the key, so that the next request computes it again.
    fn forget(&self, key: &CacheKey) {
        let mut entries = self
            .entries
            .lock()
            .expect("the lock of the cache is not poisoned");
        let mut order = self
            .order
            .lock()
            .expect("the lock of the cache is not poisoned");
        entries.remove(key);
        order.retain(|held| held != key);
    }
}
