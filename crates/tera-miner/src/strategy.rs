//! The strategies of the miner (Dokumentasi.md section 6.8).
//!
//! The walking skeleton knows one strategy: `echo`, which returns the baseline
//! unchanged. The answer is valid and the round scores `NO_IMPROVEMENT`.

use async_trait::async_trait;
use tera_core::wire::{OptimizeRequest, Solution};
use thiserror::Error;

/// A failure of a strategy.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum StrategyError {
    /// The strategy cannot answer this request.
    #[error("the strategy cannot answer this request: {0}")]
    Unsupported(String),
    /// The strategy failed.
    #[error("the strategy failed: {0}")]
    Failed(String),
}

/// A way to answer a request.
#[async_trait]
pub trait OptimizerStrategy: Send + Sync {
    /// Propose a solution for the request.
    ///
    /// # Errors
    ///
    /// Returns [`StrategyError`] when the strategy cannot answer the request.
    async fn propose(&self, request: &OptimizeRequest) -> Result<Solution, StrategyError>;
}

/// The strategy of the walking skeleton: the baseline comes back unchanged.
#[derive(Debug, Clone, Copy, Default)]
pub struct EchoStrategy;

#[async_trait]
impl OptimizerStrategy for EchoStrategy {
    async fn propose(&self, request: &OptimizeRequest) -> Result<Solution, StrategyError> {
        Ok(request.baseline.clone())
    }
}
