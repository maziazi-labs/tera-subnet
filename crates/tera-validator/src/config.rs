//! The configuration of the validator (Dokumentasi.md section 6.9).

use std::path::PathBuf;

use thiserror::Error;

/// The name of the socket of the sidecar inside the runtime directory.
pub const SOCKET_NAME: &str = "sidecar.sock";

/// The name of the directory of the store inside the runtime directory.
pub const STORE_DIR_NAME: &str = "store";

/// The time budget of one request to a miner, in milliseconds.
pub const DEFAULT_MINER_TIMEOUT_MS: u64 = 30_000;

/// The flag that lets the validator start on a host whose architecture differs from the lock
/// (Dokumentasi.md section 8.5; development only).
pub const ALLOW_ARCH_MISMATCH_FLAG: &str = "--allow-arch-mismatch";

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
    /// An argument of the command line is not known.
    #[error("the argument {0} is not an argument of tera-validator")]
    UnknownArgument(String),
}

/// The command line arguments of the validator.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ValidatorArgs {
    /// Whether the host architecture may differ from the architecture of the task lock
    /// (section 8.5; development only).
    pub allow_arch_mismatch: bool,
}

impl ValidatorArgs {
    /// Read the arguments of the command line.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::UnknownArgument`] when an argument is not known.
    pub fn parse(args: &[String]) -> Result<Self, ConfigError> {
        let mut allow_arch_mismatch = false;
        for arg in args {
            match arg.as_str() {
                ALLOW_ARCH_MISMATCH_FLAG => allow_arch_mismatch = true,
                other => return Err(ConfigError::UnknownArgument(other.to_string())),
            }
        }
        Ok(Self {
            allow_arch_mismatch,
        })
    }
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
    /// The hotkey of the owner of the subnet, who is no candidate of a round.
    pub owner_hotkey: Option<String>,
    /// The directory of the records of the rounds, of the champions, and of the average.
    pub store_dir: PathBuf,
    /// The image of the sandbox of the round.
    pub sandbox_image: Option<String>,
    /// Whether the host architecture may differ from the architecture of the task lock.
    pub allow_arch_mismatch: bool,
}

impl ValidatorConfig {
    /// Read the configuration from the environment.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when a variable is missing or holds a value the validator
    /// cannot read. `PGFIN_NETWORK` and `PGFIN_NETUID` have no default.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_env_with_args(&[])
    }

    /// Read the configuration from the environment and the arguments of the command line.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when an argument is not known, when a variable is missing,
    /// or when a variable holds a value the validator cannot read.
    pub fn from_env_with_args(args: &[String]) -> Result<Self, ConfigError> {
        let parsed = ValidatorArgs::parse(args)?;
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
        let owner_hotkey = optional("PGFIN_OWNER_HOTKEY")?;
        let store_dir = match optional("PGFIN_STORE_DIR")? {
            Some(store_dir) => PathBuf::from(store_dir),
            None => PathBuf::from(&runtime_dir).join(STORE_DIR_NAME),
        };
        let sandbox_image = optional("PGFIN_SANDBOX_IMAGE")?;
        Ok(Self {
            network,
            netuid,
            socket_path: PathBuf::from(runtime_dir).join(SOCKET_NAME),
            target,
            allow_private_miners,
            miner_timeout_ms,
            owner_hotkey,
            store_dir,
            sandbox_image,
            allow_arch_mismatch: parsed.allow_arch_mismatch,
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

#[cfg(test)]
mod tests {
    use super::{ALLOW_ARCH_MISMATCH_FLAG, ConfigError, ValidatorArgs};

    #[test]
    fn arch_mismatch_flag_is_off_by_default() {
        let args = ValidatorArgs::parse(&[]).expect("no argument is valid");
        assert!(!args.allow_arch_mismatch);
    }

    #[test]
    fn arch_mismatch_flag_is_read_from_the_arguments() {
        let args = ValidatorArgs::parse(&[ALLOW_ARCH_MISMATCH_FLAG.to_string()])
            .expect("the flag is valid");
        assert!(args.allow_arch_mismatch);
    }

    #[test]
    fn an_unknown_argument_is_refused() {
        assert_eq!(
            ValidatorArgs::parse(&["--nope".to_string()]),
            Err(ConfigError::UnknownArgument("--nope".to_string()))
        );
    }
}
