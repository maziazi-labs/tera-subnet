//! The weight setter (Dokumentasi.md section 6.6).
//!
//! The setter maps the hotkeys of the answers to the UIDs of a fresh snapshot and
//! submits the vector through the sidecar, with the scoring version as the version
//! key. The SDK owns the commit-reveal path, the clipping, and the quantisation.

use std::collections::BTreeMap;
use std::sync::Arc;

use tera_core::types::WeightSubmitResult;
use tera_scoring::constants::SCORING_VERSION;
use tera_sidecar_client::{ChainSnapshot, Sidecar, SidecarError, SyncRequest};
use thiserror::Error;

/// Why the validator may not set weights.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ReadyError {
    /// The chain does not commit the weights and reveal them later.
    #[error("the commit-reveal of the weights is off; the chain would refuse the weights")]
    CommitRevealDisabled,
    /// The hotkey of the validator may not validate.
    #[error("the hotkey {0} has no validator permit")]
    NoValidatorPermit(String),
    /// The chain runs a newer scoring version than the validator.
    #[error(
        "the chain runs the scoring version {chain}, the validator runs {local}; the chain would refuse the weights"
    )]
    OutdatedScoringVersion {
        /// The version of the chain.
        chain: u64,
        /// The version of the validator.
        local: u64,
    },
    /// The sidecar did not read the chain.
    #[error("the sidecar did not read the chain: {0}")]
    Chain(String),
    /// The sidecar did not answer.
    #[error("the sidecar did not answer: {0}")]
    Sidecar(String),
}

/// The setter of the weights of a round.
pub struct WeightSetter {
    sidecar: Arc<dyn Sidecar>,
    netuid: u16,
    scoring_version: u64,
}

impl WeightSetter {
    /// Build the setter.
    #[must_use]
    pub fn new(sidecar: Arc<dyn Sidecar>, netuid: u16) -> Self {
        Self {
            sidecar,
            netuid,
            scoring_version: SCORING_VERSION,
        }
    }

    /// The version key the weights carry.
    #[must_use]
    pub fn scoring_version(&self) -> u64 {
        self.scoring_version
    }

    /// Check that the chain will take the weights of this validator.
    ///
    /// # Errors
    ///
    /// Returns [`ReadyError`] when the commit-reveal is off, when the hotkey of the
    /// validator has no permit, or when the chain runs a newer scoring version.
    pub async fn assert_ready(&self) -> Result<(), ReadyError> {
        let ping = self
            .sidecar
            .ping()
            .await
            .map_err(|error| ReadyError::Sidecar(error.to_string()))?;
        let snapshot = self.snapshot().await?;

        if !snapshot.hyperparameters.commit_reveal_weights_enabled {
            return Err(ReadyError::CommitRevealDisabled);
        }
        let permitted = snapshot
            .neurons
            .iter()
            .any(|neuron| neuron.hotkey == ping.hotkey_ss58 && neuron.validator_permit);
        if !permitted {
            return Err(ReadyError::NoValidatorPermit(ping.hotkey_ss58));
        }
        if snapshot.hyperparameters.weights_version > self.scoring_version {
            return Err(ReadyError::OutdatedScoringVersion {
                chain: snapshot.hyperparameters.weights_version,
                local: self.scoring_version,
            });
        }
        Ok(())
    }

    /// Submit the weights of the round.
    ///
    /// The weights are keyed by hotkey; the hotkeys that are not in the metagraph are
    /// left out. The call is skipped when the vector is empty, or when the chain has
    /// not yet passed the rate limit of the validator.
    pub async fn submit(&self, weights: &BTreeMap<String, f64>) -> WeightSubmitResult {
        let snapshot = match self.snapshot().await {
            Ok(snapshot) => snapshot,
            Err(error) => {
                return WeightSubmitResult {
                    ok: false,
                    block: None,
                    error_code: Some(error.to_string()),
                };
            }
        };

        let mut entries: Vec<(u16, f64)> = weights
            .iter()
            .filter(|(_, weight)| **weight > 0.0)
            .filter_map(|(hotkey, weight)| {
                snapshot
                    .neurons
                    .iter()
                    .find(|neuron| &neuron.hotkey == hotkey)
                    .map(|neuron| (neuron.uid, *weight))
            })
            .collect();
        if entries.is_empty() {
            return WeightSubmitResult {
                ok: false,
                block: None,
                error_code: Some("EMPTY_WEIGHT_VECTOR".to_string()),
            };
        }
        entries.sort_by_key(|(uid, _)| *uid);

        if let Some(code) = self.rate_limit(&snapshot).await {
            return WeightSubmitResult {
                ok: false,
                block: None,
                error_code: Some(code),
            };
        }

        let uids: Vec<u16> = entries.iter().map(|(uid, _)| *uid).collect();
        let values: Vec<f64> = entries.iter().map(|(_, weight)| *weight).collect();
        match self
            .sidecar
            .set_weights(self.netuid, &uids, &values, self.scoring_version)
            .await
        {
            Ok(answer) => WeightSubmitResult {
                ok: answer.ok,
                block: answer.block,
                error_code: if answer.ok {
                    None
                } else {
                    Some("REJECTED".to_string())
                },
            },
            Err(SidecarError::Failed(code, _)) => WeightSubmitResult {
                ok: false,
                block: None,
                error_code: Some(code),
            },
            Err(other) => WeightSubmitResult {
                ok: false,
                block: None,
                error_code: Some(other.to_string()),
            },
        }
    }

    /// Read the state of the subnet.
    async fn snapshot(&self) -> Result<ChainSnapshot, ReadyError> {
        let request = SyncRequest {
            netuid: self.netuid,
            block_hashes: Vec::new(),
            trust_metagraph_senders: true,
        };
        self.sidecar
            .sync_chain(request)
            .await
            .map_err(|error| ReadyError::Chain(error.to_string()))
    }

    /// The code of the rate limit, when the chain has not passed it yet.
    async fn rate_limit(&self, snapshot: &ChainSnapshot) -> Option<String> {
        let ping = self.sidecar.ping().await.ok()?;
        let uid = snapshot
            .neurons
            .iter()
            .find(|neuron| neuron.hotkey == ping.hotkey_ss58)
            .map(|neuron| neuron.uid);
        let since = snapshot
            .blocks_since_last_weights
            .get(&ping.hotkey_ss58)
            .or_else(|| {
                uid.and_then(|uid| snapshot.blocks_since_last_weights.get(&uid.to_string()))
            })
            .copied()?;
        if since < u64::from(snapshot.hyperparameters.weights_rate_limit) {
            Some("RATE_LIMITED".to_string())
        } else {
            None
        }
    }
}
