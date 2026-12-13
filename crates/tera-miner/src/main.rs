//! Miner binary: `axum` service, answer cache, and the `echo` and `llm_loop` strategies.
//!
//! Specification: Dokumentasi.md section 5.1 and section 6.8. Work lane: lane:chain. Built by CM-19.
//!
//! The walking skeleton (CM-05) serves the `echo` strategy: the baseline of the request
//! comes back unchanged, which is a valid answer and scores `NO_IMPROVEMENT`.

use std::process::ExitCode;
use std::sync::Arc;

use tera_miner::config::{MinerConfig, Strategy};
use tera_miner::service::{MinerState, router};
use tera_miner::strategy::EchoStrategy;
use tera_sidecar_client::{Sidecar, UdsSidecar};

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
        match config.strategy {
            Strategy::Echo => "echo",
        }
    );

    let sidecar: Arc<dyn Sidecar> = Arc::new(UdsSidecar::new(config.socket_path.clone()));
    let ping = match sidecar.ping().await {
        Ok(ping) => ping,
        Err(error) => {
            eprintln!(
                "tera-miner: the sidecar at {} does not answer: {error}",
                config.socket_path.display()
            );
            return ExitCode::from(1);
        }
    };
    println!(
        "tera-miner: sidecar ok, hotkey {}, sdk {}",
        ping.hotkey_ss58, ping.sdk_version
    );

    let strategy: Arc<dyn tera_miner::strategy::OptimizerStrategy> = Arc::new(EchoStrategy);
    let state = MinerState::new(sidecar, strategy, config.netuid, config.min_validator_stake);

    let listener = match tokio::net::TcpListener::bind(config.bind).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("tera-miner: cannot listen on {}: {error}", config.bind);
            return ExitCode::from(1);
        }
    };
    println!("tera-miner: listening on {}", config.bind);

    if let Err(error) = axum::serve(listener, router(state)).await {
        eprintln!("tera-miner: the service stopped: {error}");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}
