//! Miner binary: `axum` service, answer cache, and the `echo`, `llm_loop`, and `external`
//! strategies.
//!
//! Specification: Dokumentasi.md section 5.1 and section 6.8. Work lane: lane:chain. Built by CM-19.
//!
//! The walking skeleton (CM-05) serves the `echo` strategy: the baseline of the request
//! comes back unchanged, which is a valid answer and scores `NO_IMPROVEMENT`.

use std::process::{ExitCode, Stdio};
use std::sync::Arc;
use std::time::Duration;

use tera_miner::config::{MAX_TOKENS_PER_REQUEST, MINER_BUDGET_S, MinerConfig, Strategy};
use tera_miner::llm::HttpLlmClient;
use tera_miner::service::{MinerState, router};
use tera_miner::strategy::{EchoStrategy, ExternalStrategy, LlmLoopStrategy, OptimizerStrategy};
use tera_sidecar_client::{Sidecar, UdsSidecar};
use tokio::process::{Child, Command};

/// The time the miner waits for the sidecar it starts.
const SIDECAR_WAIT: Duration = Duration::from_secs(10);

/// The child process of the sidecar, killed when the miner stops.
struct SidecarChild(Child);

impl Drop for SidecarChild {
    fn drop(&mut self) {
        let _ = self.0.start_kill();
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let config = match MinerConfig::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("tera-miner: {error}");
            return ExitCode::from(2);
        }
    };

    println!(
        "tera-miner: network {}, netuid {}, strategy {}",
        config.network,
        config.netuid,
        config.strategy.as_str()
    );

    // The sidecar of the miner. With PGFIN_SPAWN_SIDECAR the miner starts it as a child
    // process; otherwise it talks to the socket of a sidecar that is already running, which
    // is the mode of scripts/check_testnet.sh.
    //
    // The child is started with PGFIN_SIDECAR_PROGRAM (python3 by default), so the program
    // must be able to import tera_sidecar: the operator sets PYTHONPATH, or installs the
    // package of the sidecar. The miner stops when the sidecar stops; the restart with a
    // back-off belongs to the supervisor of the sidecar client, which does not export the
    // command of the sidecar yet.
    let mut child = None;
    if config.spawn_sidecar {
        match start_sidecar(&config) {
            Ok(process) => child = Some(process),
            Err(error) => {
                eprintln!("tera-miner: {error}");
                return ExitCode::from(1);
            }
        }
    }

    let sidecar: Arc<dyn Sidecar> = Arc::new(UdsSidecar::new(config.socket_path.clone()));
    match wait_for_sidecar(&sidecar).await {
        Ok(ping) => println!(
            "tera-miner: sidecar ok, hotkey {}, sdk {}",
            ping.hotkey_ss58, ping.sdk_version
        ),
        Err(error) => {
            eprintln!(
                "tera-miner: the sidecar at {} does not answer: {error}",
                config.socket_path.display()
            );
            return ExitCode::from(1);
        }
    }

    let strategy = match build_strategy(&config) {
        Ok(strategy) => strategy,
        Err(error) => {
            eprintln!("tera-miner: {error}");
            return ExitCode::from(2);
        }
    };

    let state = MinerState::new(sidecar, strategy, config.netuid, config.min_validator_stake);

    let listener = match tokio::net::TcpListener::bind(config.bind).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("tera-miner: cannot listen on {}: {error}", config.bind);
            return ExitCode::from(1);
        }
    };
    println!("tera-miner: listening on {}", config.bind);

    let service = axum::serve(listener, router(state));
    let outcome = if let Some(mut child) = child {
        tokio::select! {
            result = service => result,
            status = child.0.wait() => {
                eprintln!("tera-miner: the sidecar stopped: {status:?}");
                Err(std::io::Error::other("the sidecar stopped"))
            }
        }
    } else {
        service.await
    };

    if let Err(error) = outcome {
        eprintln!("tera-miner: the service stopped: {error}");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

/// Start the sidecar of the miner as a child process.
fn start_sidecar(config: &MinerConfig) -> Result<SidecarChild, String> {
    let child = Command::new(&config.sidecar_program)
        .arg("-m")
        .arg("tera_sidecar")
        .arg("--socket")
        .arg(&config.socket_path)
        .arg("--network")
        .arg(&config.network)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| format!("the sidecar does not start: {error}"))?;
    Ok(SidecarChild(child))
}

/// Wait for the sidecar to answer, for a short while.
async fn wait_for_sidecar(sidecar: &Arc<dyn Sidecar>) -> Result<tera_sidecar_client::Ping, String> {
    let deadline = tokio::time::Instant::now() + SIDECAR_WAIT;
    loop {
        match sidecar.ping().await {
            Ok(ping) => return Ok(ping),
            Err(error) => {
                if tokio::time::Instant::now() >= deadline {
                    return Err(error.to_string());
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// The strategy the miner answers with.
fn build_strategy(config: &MinerConfig) -> Result<Arc<dyn OptimizerStrategy>, String> {
    match config.strategy {
        Strategy::Echo => Ok(Arc::new(EchoStrategy)),
        Strategy::External => {
            let command = config
                .strategy_cmd
                .clone()
                .ok_or("PGFIN_STRATEGY_CMD is not set")?;
            Ok(Arc::new(ExternalStrategy::new(
                command,
                Duration::from_secs(MINER_BUDGET_S),
            )))
        }
        Strategy::LlmLoop => {
            let url = config
                .llm_base_url
                .clone()
                .ok_or("PGFIN_LLM_BASE_URL is not set")?;
            let model = config
                .llm_model
                .clone()
                .ok_or("PGFIN_LLM_MODEL is not set")?;
            let key_file = config
                .llm_api_key_file
                .clone()
                .ok_or("PGFIN_LLM_API_KEY_FILE is not set")?;
            let key = std::fs::read_to_string(&key_file)
                .map_err(|error| format!("the key file cannot be read: {error}"))?;
            let client = HttpLlmClient::new(url, model, key.trim(), MAX_TOKENS_PER_REQUEST)
                .map_err(|error| error.to_string())?;
            Ok(Arc::new(LlmLoopStrategy::new(
                Arc::new(client),
                config.profile,
            )))
        }
    }
}
