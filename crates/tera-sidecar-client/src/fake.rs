//! A fake sidecar for the Rust tests (Dokumentasi.md section 5.6).
//!
//! The fake speaks the same protocol as the real sidecar, so no Rust test needs Python.

use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;
use http::HeaderMap;

use crate::{AuthError, ChainSnapshot, Ping, SetWeightsOk, Sidecar, SidecarError, SyncRequest};

/// One call the fake recorded.
#[derive(Debug, Clone, PartialEq)]
pub enum Call {
    /// `ping`.
    Ping,
    /// `sign_request`.
    SignRequest {
        /// The method of the request.
        method: String,
        /// The target of the request.
        target: String,
        /// The body of the request.
        body: Vec<u8>,
        /// The hotkey the request is signed for.
        receiver_ss58: String,
    },
    /// `verify_request`.
    VerifyRequest {
        /// The method of the request.
        method: String,
        /// The target of the request.
        target: String,
        /// The body of the request.
        body: Vec<u8>,
    },
    /// `sync_chain`.
    SyncChain(SyncRequest),
    /// `set_weights`.
    SetWeights {
        /// The subnet of the weights.
        netuid: u16,
        /// The uids of the weights.
        uids: Vec<u16>,
        /// The weights themselves.
        weights: Vec<f64>,
        /// The version key of the round.
        version_key: u64,
    },
}

/// A sidecar that answers from memory.
pub struct FakeSidecar {
    calls: Mutex<Vec<Call>>,
    ping: Ping,
    snapshot: ChainSnapshot,
    auth_failure: Option<AuthError>,
    weights_failure: Option<String>,
}

impl FakeSidecar {
    /// A fake that answers `ping` and `sync_chain` with fixed values.
    #[must_use]
    pub fn new() -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            ping: Ping {
                sdk_version: "11.3.11".to_string(),
                network: "test".to_string(),
                hotkey_ss58: "validator-of-uid-7".to_string(),
            },
            snapshot: ChainSnapshot {
                block: 1_042,
                finalized_block: 1_040,
                block_hashes: BTreeMap::new(),
                neurons: Vec::new(),
                hyperparameters: crate::Hyperparameters {
                    weights_version: 1,
                    min_allowed_weights: 3,
                    commit_reveal_weights_enabled: true,
                    tempo: 360,
                    weights_rate_limit: 100,
                },
                blocks_since_last_weights: BTreeMap::new(),
            },
            auth_failure: None,
            weights_failure: None,
        }
    }

    /// Make every verification fail with the given error.
    pub fn fail_auth(&mut self, error: AuthError) -> &mut Self {
        self.auth_failure = Some(error);
        self
    }

    /// Make every weight submission fail with the given code.
    pub fn fail_weights(&mut self, code: &str) -> &mut Self {
        self.weights_failure = Some(code.to_string());
        self
    }

    /// Every call the fake recorded, in order.
    #[must_use]
    pub fn calls(&self) -> Vec<Call> {
        self.calls
            .lock()
            .expect("the lock of the fake is not poisoned")
            .clone()
    }
}

impl Default for FakeSidecar {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Sidecar for FakeSidecar {
    async fn ping(&self) -> Result<Ping, SidecarError> {
        self.calls
            .lock()
            .expect("the lock of the fake is not poisoned")
            .push(Call::Ping);
        Ok(self.ping.clone())
    }

    async fn sign_request(
        &self,
        method: &str,
        target: &str,
        body: &[u8],
        receiver_ss58: &str,
    ) -> Result<HeaderMap, SidecarError> {
        self.calls
            .lock()
            .expect("the lock of the fake is not poisoned")
            .push(Call::SignRequest {
                method: method.to_string(),
                target: target.to_string(),
                body: body.to_vec(),
                receiver_ss58: receiver_ss58.to_string(),
            });
        let mut headers = HeaderMap::new();
        headers.insert(
            "X-Bittensor-Hotkey",
            self.ping.hotkey_ss58.parse().map_err(|_| {
                SidecarError::Protocol("the hotkey of the fake is not a header value".to_string())
            })?,
        );
        Ok(headers)
    }

    async fn verify_request(
        &self,
        method: &str,
        target: &str,
        headers: &HeaderMap,
        body: &[u8],
    ) -> Result<String, AuthError> {
        self.calls
            .lock()
            .expect("the lock of the fake is not poisoned")
            .push(Call::VerifyRequest {
                method: method.to_string(),
                target: target.to_string(),
                body: body.to_vec(),
            });
        if let Some(error) = &self.auth_failure {
            return Err(error.clone());
        }
        let _ = headers;
        Ok(self.ping.hotkey_ss58.clone())
    }

    async fn sync_chain(&self, req: SyncRequest) -> Result<ChainSnapshot, SidecarError> {
        self.calls
            .lock()
            .expect("the lock of the fake is not poisoned")
            .push(Call::SyncChain(req));
        Ok(self.snapshot.clone())
    }

    async fn set_weights(
        &self,
        netuid: u16,
        uids: &[u16],
        weights: &[f64],
        version_key: u64,
    ) -> Result<SetWeightsOk, SidecarError> {
        self.calls
            .lock()
            .expect("the lock of the fake is not poisoned")
            .push(Call::SetWeights {
                netuid,
                uids: uids.to_vec(),
                weights: weights.to_vec(),
                version_key,
            });
        if let Some(code) = &self.weights_failure {
            return Err(SidecarError::Failed(
                code.clone(),
                "the fake refuses".to_string(),
            ));
        }
        Ok(SetWeightsOk {
            ok: true,
            block: Some(1_043),
        })
    }
}
