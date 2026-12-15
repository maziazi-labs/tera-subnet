//! The round runner of the walking skeleton (Dokumentasi.md sections 6.6 and 3.1).
//!
//! The skeleton runs one round: it reads the metagraph through the sidecar, it asks
//! one miner, and it keeps the answer. It holds no score and no weight, so the full
//! runner of [`crate::round`] replaces it; the skeleton stays as the test of the
//! signed round trip between the validator and one miner.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};
use tera_core::config::{round_id as round_of_block, task_for_round};
use tera_core::types::MinerFailure;
use tera_core::wire::{
    Ident, Limits, OptimizeRequest, OptimizeResponse, ParamSpec, PgType, ResultOrder,
    SchemaVersion, Solution,
};
use tera_sidecar_client::{ChainSnapshot, Sidecar, SyncRequest};
use thiserror::Error;
use uuid::Uuid;

use crate::miner_client::{MinerClient, MinerEndpoint};

/// The dataset the skeleton names; the real images arrive with the task registry.
pub const SKELETON_DATASET_ID: &str = "skeleton";

/// The most indexes a solution of the skeleton may carry.
pub const SKELETON_MAX_NEW_INDEXES: u32 = 3;

/// The most bytes the statement of the skeleton may have.
pub const SKELETON_MAX_SQL_BYTES: u32 = 200_000;

/// The time budget of one statement of the skeleton, in milliseconds.
pub const SKELETON_STATEMENT_TIMEOUT_MS: u32 = 5_000;

/// Why a round did not happen.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SkeletonError {
    /// The sidecar did not read the chain.
    #[error("the sidecar did not read the chain: {0}")]
    Chain(String),
    /// The metagraph holds no miner with an axon.
    #[error("the metagraph holds no miner with an axon")]
    NoMinerInMetagraph,
    /// No miner of the metagraph serves on the address that was asked for.
    #[error("no neuron of the metagraph serves on {0}")]
    NoMinerAt(String),
    /// The skeleton could not build the request.
    #[error("the request cannot be built: {0}")]
    Request(String),
    /// The miner did not answer.
    #[error("the miner failed: {reason:?}: {detail}")]
    Miner {
        /// Why the miner failed.
        reason: tera_core::error::RejectReason,
        /// What happened, in words.
        detail: String,
    },
}

impl From<MinerFailure> for SkeletonError {
    fn from(failure: MinerFailure) -> Self {
        Self::Miner {
            reason: failure.reason,
            detail: failure.detail,
        }
    }
}

/// What one round produced.
#[derive(Debug, Clone, PartialEq)]
pub struct RoundOutcome {
    /// The round the answer belongs to.
    pub round_id: u64,
    /// The task of the round.
    pub task_id: String,
    /// The identifier of the request.
    pub request_id: Uuid,
    /// The miner that answered.
    pub endpoint: MinerEndpoint,
    /// The answer of the miner.
    pub response: OptimizeResponse,
    /// How long the round trip took.
    pub duration: Duration,
}

/// The runner of one round.
pub struct SkeletonRunner {
    sidecar: Arc<dyn Sidecar>,
    client: Arc<MinerClient>,
    netuid: u16,
    target: Option<String>,
}

impl SkeletonRunner {
    /// Build the runner.
    #[must_use]
    pub fn new(
        sidecar: Arc<dyn Sidecar>,
        client: Arc<MinerClient>,
        netuid: u16,
        target: Option<String>,
    ) -> Self {
        Self {
            sidecar,
            client,
            netuid,
            target,
        }
    }

    /// Read the state of the subnet.
    ///
    /// # Errors
    ///
    /// Returns [`SkeletonError`] when the sidecar does not answer.
    pub async fn snapshot(&self) -> Result<ChainSnapshot, SkeletonError> {
        let request = SyncRequest {
            netuid: self.netuid,
            block_hashes: Vec::new(),
            trust_metagraph_senders: true,
        };
        self.sidecar
            .sync_chain(request)
            .await
            .map_err(|error| SkeletonError::Chain(error.to_string()))
    }

    /// Run one round.
    ///
    /// # Errors
    ///
    /// Returns [`SkeletonError`] when the chain cannot be read, when the metagraph holds
    /// no miner to ask, or when the miner does not answer.
    pub async fn run(&self) -> Result<RoundOutcome, SkeletonError> {
        let snapshot = self.snapshot().await?;
        let round_id = round_of_block(snapshot.block);
        let task_id = task_for_round(round_id);
        let endpoint = pick_endpoint(&snapshot, self.target.as_deref())?;
        let request = skeleton_request(task_id, round_id, deadline_in_ms(self.client.timeout()))?;

        let started = Instant::now();
        let response = self.client.optimize(&endpoint, &request).await?;
        let duration = started.elapsed();

        Ok(RoundOutcome {
            round_id,
            task_id: task_id.to_string(),
            request_id: request.request_id,
            endpoint,
            response,
            duration,
        })
    }
}

/// The miner the validator asks: the one that serves on the address that was asked
/// for, or the first one of the metagraph.
fn pick_endpoint(
    snapshot: &ChainSnapshot,
    target: Option<&str>,
) -> Result<MinerEndpoint, SkeletonError> {
    let wanted = match target {
        None => None,
        Some(target) => Some(
            target
                .parse::<SocketAddr>()
                .map_err(|_| SkeletonError::NoMinerAt(target.to_string()))?,
        ),
    };
    for neuron in &snapshot.neurons {
        let Some(axon) = neuron.axon.as_deref() else {
            continue;
        };
        let Some(address) = axon.parse::<SocketAddr>().ok() else {
            continue;
        };
        match wanted {
            Some(wanted) if wanted == address => {
                return Ok(MinerEndpoint {
                    hotkey: neuron.hotkey.clone(),
                    address,
                });
            }
            Some(_) => {}
            None => {
                return Ok(MinerEndpoint {
                    hotkey: neuron.hotkey.clone(),
                    address,
                });
            }
        }
    }
    match target {
        Some(target) => Err(SkeletonError::NoMinerAt(target.to_string())),
        None => Err(SkeletonError::NoMinerInMetagraph),
    }
}

/// The request of the skeleton: the anchor of the round, with the parameters of the
/// task registry that is not built yet.
fn skeleton_request(
    task_id: &str,
    round_id: u64,
    deadline_unix_ms: u64,
) -> Result<OptimizeRequest, SkeletonError> {
    let name = Ident::new("limit").map_err(|error| SkeletonError::Request(error.to_string()))?;
    let mut params = Map::new();
    params.insert("limit".to_string(), Value::from(10_i64));
    Ok(OptimizeRequest {
        schema_version: SchemaVersion::current(),
        request_id: Uuid::new_v4(),
        task_id: task_id.to_string(),
        round_id,
        deadline_unix_ms,
        dataset_id: SKELETON_DATASET_ID.to_string(),
        ddl: vec![
            "-- the walking skeleton carries no dataset; the task registry arrives with CM-14"
                .to_string(),
        ],
        param_specs: vec![ParamSpec {
            name,
            pg_type: PgType::Int8,
        }],
        public_params: vec![params],
        result_order: ResultOrder::Ordered,
        baseline: Solution {
            rewritten_sql: "SELECT 1 AS anchor LIMIT $1".to_string(),
            new_indexes: Vec::new(),
        },
        baseline_plan: None,
        champion: None,
        champion_buffers: None,
        limits: Limits {
            max_new_indexes: SKELETON_MAX_NEW_INDEXES,
            max_sql_bytes: SKELETON_MAX_SQL_BYTES,
            statement_timeout_ms: SKELETON_STATEMENT_TIMEOUT_MS,
        },
    })
}

/// The deadline of the round, in milliseconds since the epoch.
fn deadline_in_ms(timeout: Duration) -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO);
    let now_ms = u64::try_from(now.as_millis()).unwrap_or(u64::MAX);
    let timeout_ms = u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX);
    now_ms.saturating_add(timeout_ms)
}
