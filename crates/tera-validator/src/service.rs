//! The service loop of the validator (Dokumentasi.md sections 3.1 and 3.2).
//!
//! The validator stays up and plays every round until the operator stops it. It reads
//! the block of the chain, runs the round when the store holds no record of it, and
//! waits for the start of the next round. The task, the image of the sandbox, and the
//! budget of the requests are resolved again for every round through the builder of the
//! runner. A failed round is logged and the loop goes on; a chain that does not answer
//! is retried with a growing delay that has an upper limit. On SIGTERM the round in
//! flight finishes its write and the service returns, so the binary exits with code 0.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tera_core::config::{round_id as round_of_block, task_for_round};
use tera_core::types::RoundRecord;

use crate::round::{BLOCK_SECONDS, ChainReader, RoundRunner};
use crate::store::Store;

/// The seconds between two reads of the block while the validator waits for the next round.
pub const ROUND_POLL: Duration = Duration::from_secs(BLOCK_SECONDS);

/// The first delay of a retry of the chain.
pub const CHAIN_RETRY_INITIAL: Duration = Duration::from_secs(1);

/// The longest delay of a retry of the chain.
pub const CHAIN_RETRY_MAX: Duration = Duration::from_secs(60);

/// Builds the runner of one round from the block of the chain and the round.
pub type RoundBuilder = dyn Fn(u64, u64) -> Result<RoundRunner, String> + Send + Sync;

/// The wait of the service: the poll for the next round and the back-off of the chain.
#[async_trait]
pub trait Scheduler: Send + Sync {
    /// Wait for the duration.
    async fn sleep(&self, duration: Duration);
}

/// The scheduler of the binary: it waits on the clock of the runtime.
pub struct SystemScheduler;

#[async_trait]
impl Scheduler for SystemScheduler {
    async fn sleep(&self, duration: Duration) {
        tokio::time::sleep(duration).await;
    }
}

/// The shutdown signal of the service.
///
/// The binary triggers it on SIGTERM; a test triggers it with [`ShutdownTrigger`].
pub struct Shutdown {
    changed: tokio::sync::watch::Receiver<bool>,
}

/// The trigger of the shutdown of the service.
#[derive(Clone)]
pub struct ShutdownTrigger {
    changed: Arc<tokio::sync::watch::Sender<bool>>,
}

impl Shutdown {
    /// A shutdown signal and the trigger that stops the service.
    #[must_use]
    pub fn new() -> (ShutdownTrigger, Self) {
        let (sender, receiver) = tokio::sync::watch::channel(false);
        (
            ShutdownTrigger {
                changed: Arc::new(sender),
            },
            Self { changed: receiver },
        )
    }

    /// Whether the operator asked the service to stop.
    #[must_use]
    pub fn is_requested(&self) -> bool {
        *self.changed.borrow()
    }

    /// Wait until the operator asks the service to stop.
    async fn wait(&mut self) {
        if self.is_requested() {
            return;
        }
        let _ = self.changed.changed().await;
    }
}

impl ShutdownTrigger {
    /// Ask the service to stop.
    pub fn trigger(&self) {
        let _ = self.changed.send(true);
    }
}

/// The growing delay of the retry of the chain: it doubles up to the upper limit.
struct Backoff {
    initial: Duration,
    next: Duration,
    max: Duration,
}

impl Backoff {
    fn new(initial: Duration, max: Duration) -> Self {
        Self {
            initial,
            next: initial.min(max),
            max,
        }
    }

    /// The delay of the next retry; the delay after it is the double, up to the limit.
    fn delay(&mut self) -> Duration {
        let delay = self.next;
        self.next = delay.saturating_mul(2).min(self.max);
        delay
    }

    /// The chain answered: the next retry starts from the first delay again.
    fn reset(&mut self) {
        self.next = self.initial;
    }
}

/// The service of the validator: it plays round after round until it is stopped.
pub struct Service {
    chain: Arc<dyn ChainReader>,
    store: Store,
    netuid: u16,
    build_round: Arc<RoundBuilder>,
    scheduler: Arc<dyn Scheduler>,
    poll: Duration,
    retry_initial: Duration,
    retry_max: Duration,
}

impl Service {
    /// Build the service.
    #[must_use]
    pub fn new(
        chain: Arc<dyn ChainReader>,
        store: Store,
        netuid: u16,
        build_round: Arc<RoundBuilder>,
    ) -> Self {
        Self {
            chain,
            store,
            netuid,
            build_round,
            scheduler: Arc::new(SystemScheduler),
            poll: ROUND_POLL,
            retry_initial: CHAIN_RETRY_INITIAL,
            retry_max: CHAIN_RETRY_MAX,
        }
    }

    /// The service that waits through another scheduler.
    #[must_use]
    pub fn with_scheduler(mut self, scheduler: Arc<dyn Scheduler>) -> Self {
        self.scheduler = scheduler;
        self
    }

    /// The service that polls the block of the chain in another rhythm.
    #[must_use]
    pub fn with_poll(mut self, poll: Duration) -> Self {
        self.poll = poll;
        self
    }

    /// The service that retries the chain with another delay.
    #[must_use]
    pub fn with_retry(mut self, initial: Duration, max: Duration) -> Self {
        self.retry_initial = initial;
        self.retry_max = max;
        self
    }

    /// Play the rounds until the operator asks the service to stop.
    ///
    /// The round in flight finishes before the service returns; a round after the
    /// request of the shutdown is not started.
    pub async fn run(&self, mut shutdown: Shutdown) {
        let mut backoff = Backoff::new(self.retry_initial, self.retry_max);
        let mut block = None;
        loop {
            if shutdown.is_requested() {
                break;
            }
            let current = match block.take() {
                Some(block) => block,
                None => match self.read_block(&mut backoff, &mut shutdown).await {
                    Some(block) => block,
                    None => break,
                },
            };
            if shutdown.is_requested() {
                break;
            }
            let round_id = round_of_block(current);
            self.play_round(current, round_id).await;
            if shutdown.is_requested() {
                break;
            }
            match self
                .wait_for_next_round(round_id, &mut backoff, &mut shutdown)
                .await
            {
                Some(next) => block = Some(next),
                None => break,
            }
        }
    }

    /// Run the round at the block when the store holds no record of it yet.
    async fn play_round(&self, block: u64, round_id: u64) {
        match self.store.load_round(round_id) {
            Ok(Some(record)) => {
                println!(
                    "tera-validator: the round {round_id} is recorded already with {} answers; waiting for the next round",
                    record.entries.len()
                );
                return;
            }
            Ok(None) => {}
            Err(error) => {
                eprintln!("tera-validator: the round {round_id} failed: {error}");
                return;
            }
        }
        println!(
            "tera-validator: the chain is in the round {round_id}, task {}",
            task_for_round(round_id)
        );
        let runner = match (self.build_round)(block, round_id) {
            Ok(runner) => runner,
            Err(error) => {
                eprintln!("tera-validator: the round {round_id} failed: {error}");
                return;
            }
        };
        match runner.run(round_id).await {
            Ok(record) => report(&record),
            Err(error) => eprintln!("tera-validator: the round {round_id} failed: {error}"),
        }
    }

    /// Read the block of the chain, retrying with a growing delay while the chain does
    /// not answer.
    ///
    /// Returns `None` when the operator asked the service to stop.
    async fn read_block(&self, backoff: &mut Backoff, shutdown: &mut Shutdown) -> Option<u64> {
        loop {
            if shutdown.is_requested() {
                return None;
            }
            match self.chain.snapshot(self.netuid, &[]).await {
                Ok(snapshot) => {
                    backoff.reset();
                    return Some(snapshot.block);
                }
                Err(error) => {
                    let delay = backoff.delay();
                    eprintln!(
                        "tera-validator: the chain did not answer: {error}; the read is retried in {} s",
                        delay.as_secs()
                    );
                    if !self.wait(delay, shutdown).await {
                        return None;
                    }
                }
            }
        }
    }

    /// Wait for the start of the round after the round that just played.
    ///
    /// Returns the block of the next round, or `None` when the operator asked the
    /// service to stop.
    async fn wait_for_next_round(
        &self,
        round_id: u64,
        backoff: &mut Backoff,
        shutdown: &mut Shutdown,
    ) -> Option<u64> {
        loop {
            let block = self.read_block(backoff, shutdown).await?;
            if round_of_block(block) > round_id {
                return Some(block);
            }
            if !self.wait(self.poll, shutdown).await {
                return None;
            }
        }
    }

    /// Wait for the duration unless the operator asks the service to stop first.
    ///
    /// Returns `false` when the wait was cut short by the shutdown.
    async fn wait(&self, duration: Duration, shutdown: &mut Shutdown) -> bool {
        if shutdown.is_requested() {
            return false;
        }
        tokio::select! {
            () = self.scheduler.sleep(duration) => !shutdown.is_requested(),
            () = shutdown.wait() => false,
        }
    }
}

/// Tell what the round of the validator did.
pub fn report(record: &RoundRecord) {
    match record.champion_after.as_ref() {
        Some(champion) => println!(
            "tera-validator: the champion of the task {} holds {} rows since the round {}",
            champion.task_id, champion.r, champion.round_id
        ),
        None => println!("tera-validator: the task holds no champion"),
    }
    match record.submitted.as_ref() {
        Some(submitted) if submitted.ok => println!(
            "tera-validator: set_weights accepted at block {}",
            submitted
                .block
                .map_or_else(|| "unknown".to_string(), |block| block.to_string())
        ),
        Some(submitted) => println!(
            "tera-validator: set_weights refused: {}",
            submitted
                .error_code
                .clone()
                .unwrap_or_else(|| "unknown".to_string())
        ),
        None => println!("tera-validator: set_weights skipped"),
    }
    if record.late_start {
        println!("tera-validator: the validator started after the deadline block");
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::Backoff;

    #[test]
    fn the_backoff_doubles_up_to_the_limit_and_starts_over() {
        let mut backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(60));
        let mut delays = Vec::new();
        for _ in 0..9 {
            delays.push(backoff.delay().as_secs());
        }
        assert_eq!(delays, vec![1, 2, 4, 8, 16, 32, 60, 60, 60]);

        backoff.reset();
        assert_eq!(backoff.delay().as_secs(), 1);
    }
}
