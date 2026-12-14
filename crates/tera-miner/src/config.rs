//! The configuration of the miner (Dokumentasi.md section 6.9).

use std::net::SocketAddr;
use std::path::PathBuf;

use tera_core::config::DEFAULT_BIND;
use thiserror::Error;

/// The name of the socket of the sidecar inside the runtime directory.
pub const SOCKET_NAME: &str = "sidecar.sock";

/// The most iterations of the loop of the `llm_loop` strategy (section 6.8).
pub const MINER_MAX_ITERATIONS: usize = 6;

/// The time budget of one answer of the miner, in seconds (section 6.8).
pub const MINER_BUDGET_S: u64 = 480;

/// The most tokens one request to the model may carry (section 6.8).
pub const MAX_TOKENS_PER_REQUEST: u32 = 4096;

/// The strategies the miner knows (Dokumentasi.md section 6.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    /// The baseline comes back unchanged; the round scores `NO_IMPROVEMENT`.
    Echo,
    /// The model writes the answer, and the local guard repairs it (section 6.8).
    LlmLoop,
    /// An operator writes the answer in any language (section 6.8).
    External,
}

impl Strategy {
    /// The name of the strategy as the environment names it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Echo => "echo",
            Self::LlmLoop => "llm_loop",
            Self::External => "external",
        }
    }
}

/// The specialist profile of the `llm_loop` strategy.
///
/// The profiles are orthogonal: each one asks the model for a different kind of answer, so
/// that the miners of a round show different solvers instead of the same prompt (section 6.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StrategyProfile {
    /// The answer is an index over the columns the anchor filters on.
    IndexSpecialist,
    /// The answer is a rewrite of the anchor with common table expressions.
    CteRewrite,
    /// The answer is a rewrite of the anchor whose predicates are sargable.
    SargableFilter,
    /// The answer may be a rewrite, an index, or both.
    #[default]
    General,
}

impl StrategyProfile {
    /// The name of the profile as the environment names it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IndexSpecialist => "index_specialist",
            Self::CteRewrite => "cte_rewrite",
            Self::SargableFilter => "sargable_filter",
            Self::General => "general",
        }
    }

    /// The profile the environment names.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when the name is not one of the four profiles.
    pub fn parse(name: &str) -> Result<Self, ConfigError> {
        match name {
            "index_specialist" => Ok(Self::IndexSpecialist),
            "cte_rewrite" => Ok(Self::CteRewrite),
            "sargable_filter" => Ok(Self::SargableFilter),
            "general" => Ok(Self::General),
            other => Err(ConfigError::Invalid {
                name: "PGFIN_STRATEGY_PROFILE",
                value: other.to_string(),
                reason: "the profile is not one of index_specialist, cte_rewrite, sargable_filter, or general".to_string(),
            }),
        }
    }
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
    /// The specialist profile of the `llm_loop` strategy.
    pub profile: StrategyProfile,
    /// The OpenAI-compatible endpoint the `llm_loop` strategy calls.
    pub llm_base_url: Option<String>,
    /// The model the `llm_loop` strategy asks.
    pub llm_model: Option<String>,
    /// The file that holds the key of the model.
    pub llm_api_key_file: Option<PathBuf>,
    /// The command the `external` strategy runs.
    pub strategy_cmd: Option<String>,
    /// Whether the miner starts the sidecar as a child process.
    pub spawn_sidecar: bool,
    /// The program that starts the sidecar.
    pub sidecar_program: String,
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
            "llm_loop" => Strategy::LlmLoop,
            "external" => Strategy::External,
            other => {
                return Err(ConfigError::Invalid {
                    name: "PGFIN_STRATEGY",
                    value: other.to_string(),
                    reason: "the strategy is not one of echo, llm_loop, or external".to_string(),
                });
            }
        };
        let profile = match optional("PGFIN_STRATEGY_PROFILE")? {
            Some(name) => StrategyProfile::parse(&name)?,
            None => StrategyProfile::default(),
        };
        let llm_base_url = optional("PGFIN_LLM_BASE_URL")?;
        let llm_model = optional("PGFIN_LLM_MODEL")?;
        let llm_api_key_file = optional("PGFIN_LLM_API_KEY_FILE")?.map(PathBuf::from);
        let strategy_cmd = optional("PGFIN_STRATEGY_CMD")?;
        let spawn_sidecar = flag("PGFIN_SPAWN_SIDECAR")?;
        let sidecar_program =
            optional("PGFIN_SIDECAR_PROGRAM")?.unwrap_or_else(|| "python3".to_string());
        Ok(Self {
            network,
            netuid,
            bind,
            socket_path: PathBuf::from(runtime_dir).join(SOCKET_NAME),
            min_validator_stake,
            strategy,
            profile,
            llm_base_url,
            llm_model,
            llm_api_key_file,
            strategy_cmd,
            spawn_sidecar,
            sidecar_program,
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

/// Whether a flag of the environment is set to `1`.
fn flag(name: &'static str) -> Result<bool, ConfigError> {
    Ok(optional(name)?.is_some_and(|value| value.trim() == "1"))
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
