//! The configuration of the validator (Dokumentasi.md section 6.9).

use std::path::PathBuf;

use thiserror::Error;

/// The name of the socket of the sidecar inside the runtime directory.
pub const SOCKET_NAME: &str = "sidecar.sock";

/// The time budget of one request to a miner, in milliseconds.
pub const DEFAULT_MINER_TIMEOUT_MS: u64 = 30_000;

/// Why the configuration cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConfigError {
    /// A variable the validator cannot start without is missing.
    #[error("{0} is not set")]
    Missing(&'static str),
    /// A variable holds a value the validator cannot read.
    #[error("{name} holds {value:?}, which is not valid: {reason}")]
    Invalid {
        /// The variable that is wrong.
        name: &'static str,
        /// The value that was read.
        value: String,
        /// Why the value was rejected.
        reason: String,
    },
}

/// The configuration of the validator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatorConfig {
    /// The network the validator is on.
    pub network: String,
    /// The subnet the validator serves.
    pub netuid: u16,
    /// The socket of the sidecar of the validator.
    pub socket_path: PathBuf,
    /// The `ip:port` of the miner to ask, when it is known.
    pub target: Option<String>,
    /// Whether the validator may ask a miner on a private address.
    pub allow_private_miners: bool,
    /// The time budget of one request to a miner, in milliseconds.
    pub miner_timeout_ms: u64,
}

impl ValidatorConfig {
    /// Read the configuration from the environment.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when a variable is missing or holds a value the validator
    /// cannot read. `PGFIN_NETWORK` and `PGFIN_NETUID` have no default.
    pub fn from_env() -> Result<Self, ConfigError> {
        let network = required("PGFIN_NETWORK")?;
        let netuid = number("PGFIN_NETUID")?;
        let runtime_dir = required("PGFIN_RUNTIME_DIR")?;
        let target = optional("PGFIN_TARGET")?;
        let allow_private_miners = match optional("PGFIN_ALLOW_PRIVATE_MINERS")?.as_deref() {
            None | Some("0") => false,
            Some("1") => true,
            Some(other) => {
                return Err(ConfigError::Invalid {
                    name: "PGFIN_ALLOW_PRIVATE_MINERS",
                    value: other.to_string(),
                    reason: "the value is not 0 or 1".to_string(),
                });
            }
        };
        let miner_timeout_ms =
            optional_number("PGFIN_MINER_TIMEOUT_MS")?.unwrap_or(DEFAULT_MINER_TIMEOUT_MS);
        Ok(Self {
            network,
            netuid,
            socket_path: PathBuf::from(runtime_dir).join(SOCKET_NAME),
            target,
            allow_private_miners,
            miner_timeout_ms,
        })
    }
}

fn optional(name: &'static str) -> Result<Option<String>, ConfigError> {
    match std::env::var(name) {
        Ok(value) if value.trim().is_empty() => Ok(None),
        Ok(value) => Ok(Some(value)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(error) => Err(ConfigError::Invalid {
            name,
            value: String::new(),
            reason: error.to_string(),
        }),
    }
}

fn required(name: &'static str) -> Result<String, ConfigError> {
    optional(name)?.ok_or(ConfigError::Missing(name))
}

fn number(name: &'static str) -> Result<u16, ConfigError> {
    let value = required(name)?;
    value.parse().map_err(|_| ConfigError::Invalid {
        name,
        value,
        reason: "the value is not a number".to_string(),
    })
}

fn optional_number(name: &'static str) -> Result<Option<u64>, ConfigError> {
    let Some(value) = optional(name)? else {
        return Ok(None);
    };
    value.parse().map(Some).map_err(|_| ConfigError::Invalid {
        name,
        value,
        reason: "the value is not a number".to_string(),
    })
}
