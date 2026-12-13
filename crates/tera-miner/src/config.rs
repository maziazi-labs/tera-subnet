//! The configuration of the miner (Dokumentasi.md section 6.9).

use std::net::SocketAddr;
use std::path::PathBuf;

use tera_core::config::DEFAULT_BIND;
use thiserror::Error;

/// The name of the socket of the sidecar inside the runtime directory.
pub const SOCKET_NAME: &str = "sidecar.sock";

/// The strategies the walking skeleton knows (Dokumentasi.md section 6.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    /// The baseline comes back unchanged; the round scores `NO_IMPROVEMENT`.
    Echo,
}

/// Why the configuration cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConfigError {
    /// A variable the miner cannot start without is missing.
    #[error("{0} is not set")]
    Missing(&'static str),
    /// A variable holds a value the miner cannot read.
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

/// The configuration of the miner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MinerConfig {
    /// The network the miner is on.
    pub network: String,
    /// The subnet the miner serves.
    pub netuid: u16,
    /// The address the HTTP service listens on.
    pub bind: SocketAddr,
    /// The socket of the sidecar of the miner.
    pub socket_path: PathBuf,
    /// The least stake a caller must have to be served.
    pub min_validator_stake: u64,
    /// The strategy the miner answers with.
    pub strategy: Strategy,
}

impl MinerConfig {
    /// Read the configuration from the environment.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when a variable is missing or holds a value the miner
    /// cannot read. `PGFIN_NETWORK` and `PGFIN_NETUID` have no default.
    pub fn from_env() -> Result<Self, ConfigError> {
        let network = required("PGFIN_NETWORK")?;
        let netuid = number("PGFIN_NETUID")?;
        let bind = bind()?;
        let runtime_dir = required("PGFIN_RUNTIME_DIR")?;
        let min_validator_stake = optional_number("PGFIN_MIN_VALIDATOR_STAKE")?.unwrap_or(0);
        let strategy = match optional("PGFIN_STRATEGY")?
            .unwrap_or_else(|| "echo".to_string())
            .as_str()
        {
            "echo" => Strategy::Echo,
            other => {
                return Err(ConfigError::Invalid {
                    name: "PGFIN_STRATEGY",
                    value: other.to_string(),
                    reason: "the walking skeleton only knows the echo strategy".to_string(),
                });
            }
        };
        Ok(Self {
            network,
            netuid,
            bind,
            socket_path: PathBuf::from(runtime_dir).join(SOCKET_NAME),
            min_validator_stake,
            strategy,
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

fn bind() -> Result<SocketAddr, ConfigError> {
    let value = optional("PGFIN_BIND")?.unwrap_or_else(|| DEFAULT_BIND.to_string());
    let mut address = value
        .parse::<SocketAddr>()
        .map_err(|_| ConfigError::Invalid {
            name: "PGFIN_BIND",
            value: value.clone(),
            reason: "the value is not an address".to_string(),
        })?;
    if let Some(port) = optional("PGFIN_PORT")? {
        let port = port.parse::<u16>().map_err(|_| ConfigError::Invalid {
            name: "PGFIN_PORT",
            value: port.clone(),
            reason: "the value is not a port".to_string(),
        })?;
        address.set_port(port);
    }
    Ok(address)
}
