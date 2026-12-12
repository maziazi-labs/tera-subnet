//! The Rust client of the sidecar (Dokumentasi.md sections 5.6 and 6.2).
//!
//! The sidecar is the only Python process. It holds the wallet and calls the Bittensor
//! SDK; it has no scoring, no guard, and no policy. This crate is the way to it: the
//! [`Sidecar`] trait, the Unix socket transport, a supervisor for the child process, and
//! a fake that speaks the same protocol so no Rust test needs Python.

mod client;
mod fake;
mod supervisor;

use std::collections::BTreeMap;
use std::time::Duration;

use async_trait::async_trait;
use http::HeaderMap;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use client::UdsSidecar;
pub use fake::{Call, FakeSidecar};
pub use supervisor::Supervisor;

/// The version of the envelope (section 5.6).
pub const PROTOCOL_VERSION: u8 = 1;

/// The most bytes one line may carry (section 5.6).
pub const MAX_LINE_BYTES: usize = 1024 * 1024;

/// The time budget of one command (section 5.6).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// The time budget of `set_weights` (section 5.6).
pub const SET_WEIGHTS_TIMEOUT: Duration = Duration::from_secs(120);

/// The answer of `ping`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ping {
    /// The version of the SDK the sidecar runs.
    pub sdk_version: String,
    /// The network the sidecar is on.
    pub network: String,
    /// The hotkey of the wallet.
    pub hotkey_ss58: String,
}

/// What `sync_chain` needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncRequest {
    /// The subnet to read.
    pub netuid: u16,
    /// The blocks whose hash the caller needs.
    pub block_hashes: Vec<u64>,
    /// Whether the sender schemes of the metagraph are trusted.
    pub trust_metagraph_senders: bool,
}

/// One neuron of the metagraph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Neuron {
    /// The identifier of the neuron.
    pub uid: u16,
    /// The hotkey of the neuron.
    pub hotkey: String,
    /// The coldkey of the neuron.
    pub coldkey: String,
    /// The address the neuron serves on.
    pub axon: Option<String>,
    /// Whether the neuron may validate.
    pub validator_permit: bool,
    /// The stake of the neuron, in rao.
    pub total_stake: u64,
}

/// The hyperparameters of a subnet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hyperparameters {
    /// The version the on-chain weights carry.
    pub weights_version: u64,
    /// The least number of weights a validator must set.
    pub min_allowed_weights: u32,
    /// Whether the weights are committed and revealed later.
    pub commit_reveal_weights_enabled: bool,
    /// The number of blocks between two epochs.
    pub tempo: u32,
    /// The number of blocks a hotkey must wait between two weight sets.
    pub weights_rate_limit: u32,
}

/// The state of a subnet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChainSnapshot {
    /// The current block.
    pub block: u64,
    /// The last finalized block.
    pub finalized_block: u64,
    /// The hash of every requested block.
    pub block_hashes: BTreeMap<String, String>,
    /// The neurons of the subnet.
    pub neurons: Vec<Neuron>,
    /// The hyperparameters of the subnet.
    pub hyperparameters: Hyperparameters,
    /// The blocks since every neuron last set weights.
    pub blocks_since_last_weights: BTreeMap<String, u64>,
}

/// The answer of `set_weights`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetWeightsOk {
    /// Whether the chain took the weights.
    pub ok: bool,
    /// The block the weights landed in.
    pub block: Option<u64>,
}

/// A failure of the sidecar that is not an authentication failure.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SidecarError {
    /// The sidecar could not be reached.
    #[error("the sidecar is not reachable: {0}")]
    Transport(String),
    /// The sidecar answered something that is not the protocol.
    #[error("the sidecar answered a frame of another shape: {0}")]
    Protocol(String),
    /// The sidecar answered with a failure.
    #[error("the sidecar failed with {0}: {1}")]
    Failed(String, String),
    /// The sidecar did not answer in time.
    #[error("the sidecar did not answer within {0:?}")]
    Timeout(Duration),
}

/// A failure of the signature check (section 5.5).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AuthError {
    /// The headers are missing or malformed.
    #[error("AUTH_MALFORMED")]
    Malformed,
    /// The request was signed for another hotkey.
    #[error("AUTH_WRONG_RECEIVER")]
    WrongReceiver,
    /// The request is outside the time window.
    #[error("AUTH_STALE")]
    Stale,
    /// The request was already accepted.
    #[error("AUTH_REPLAYED")]
    Replayed,
    /// The signature, the scheme, or the sender is wrong.
    #[error("AUTH_BAD_SIGNATURE")]
    BadSignature,
    /// The sidecar answered with a code the client does not know.
    #[error("the sidecar answered with an unknown code: {0}")]
    Unknown(String),
}

impl AuthError {
    /// The code of the failure, as section 5.5 names it.
    #[must_use]
    pub fn code(&self) -> &str {
        match self {
            Self::Malformed => "AUTH_MALFORMED",
            Self::WrongReceiver => "AUTH_WRONG_RECEIVER",
            Self::Stale => "AUTH_STALE",
            Self::Replayed => "AUTH_REPLAYED",
            Self::BadSignature => "AUTH_BAD_SIGNATURE",
            Self::Unknown(code) => code,
        }
    }

    /// The failure of a code of section 5.5.
    #[must_use]
    pub fn from_code(code: &str) -> Self {
        match code {
            "AUTH_MALFORMED" => Self::Malformed,
            "AUTH_WRONG_RECEIVER" => Self::WrongReceiver,
            "AUTH_STALE" => Self::Stale,
            "AUTH_REPLAYED" => Self::Replayed,
            "AUTH_BAD_SIGNATURE" => Self::BadSignature,
            other => Self::Unknown(other.to_string()),
        }
    }
}

/// The way to the sidecar (section 6.2).
#[async_trait]
pub trait Sidecar: Send + Sync {
    /// Ask the sidecar for its version, its network, and its hotkey.
    async fn ping(&self) -> Result<Ping, SidecarError>;

    /// Sign a request and return the headers.
    async fn sign_request(
        &self,
        method: &str,
        target: &str,
        body: &[u8],
        receiver_ss58: &str,
    ) -> Result<HeaderMap, SidecarError>;

    /// Verify a request and return the hotkey of the sender.
    async fn verify_request(
        &self,
        method: &str,
        target: &str,
        headers: &HeaderMap,
        body: &[u8],
    ) -> Result<String, AuthError>;

    /// Read the state of a subnet.
    async fn sync_chain(&self, req: SyncRequest) -> Result<ChainSnapshot, SidecarError>;

    /// Submit the weights of a round.
    async fn set_weights(
        &self,
        netuid: u16,
        uids: &[u16],
        weights: &[f64],
        version_key: u64,
    ) -> Result<SetWeightsOk, SidecarError>;
}

/// Whether a caller may set weights (section 6.2).
///
/// A validator permit is always required; the stake must be at least `min_stake`.
#[must_use]
pub fn allow_caller(snapshot: &ChainSnapshot, hotkey: &str, min_stake: u64) -> bool {
    snapshot.neurons.iter().any(|neuron| {
        neuron.hotkey == hotkey && neuron.validator_permit && neuron.total_stake >= min_stake
    })
}
