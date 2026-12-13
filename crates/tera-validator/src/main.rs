//! Validator binary: round runner, evaluator, miner client, store, and weight setter.
//!
//! Specification: Dokumentasi.md section 6.5, section 6.6, and section 8.4. Work lane: lane:sandbox and lane:chain. Built by CM-16, CM-20, CM-21.
//!
//! The walking skeleton (CM-05) runs one round: it signs one request to one miner
//! through its sidecar, and it submits the weights of the round through the same
//! sidecar.

use std::collections::BTreeMap;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use tera_sidecar_client::{Sidecar, UdsSidecar};
use tera_validator::config::ValidatorConfig;
use tera_validator::miner_client::MinerClient;
use tera_validator::round::RoundRunner;
use tera_validator::weights::WeightSetter;

#[tokio::main]
async fn main() -> ExitCode {
    let config = match ValidatorConfig::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("tera-validator: {error}");
            return ExitCode::from(2);
        }
    };

    println!(
        "tera-validator: network {}, netuid {}",
        config.network, config.netuid
    );

    let sidecar: Arc<dyn Sidecar> = Arc::new(UdsSidecar::new(config.socket_path.clone()));
    let ping = match sidecar.ping().await {
        Ok(ping) => ping,
        Err(error) => {
            eprintln!(
                "tera-validator: the sidecar at {} does not answer: {error}",
                config.socket_path.display()
            );
            return ExitCode::from(1);
        }
    };
    println!(
        "tera-validator: sidecar ok, hotkey {}, sdk {}",
        ping.hotkey_ss58, ping.sdk_version
    );

    let setter = WeightSetter::new(Arc::clone(&sidecar), config.netuid);
    if let Err(error) = setter.assert_ready().await {
        eprintln!("tera-validator: the chain would refuse the weights: {error}");
        return ExitCode::from(1);
    }
    println!(
        "tera-validator: validator ready, permit ok, scoring version {}",
        setter.scoring_version()
    );

    let client = Arc::new(MinerClient::new(
        Arc::clone(&sidecar),
        config.allow_private_miners,
        Duration::from_millis(config.miner_timeout_ms),
    ));
    let runner = RoundRunner::new(
        Arc::clone(&sidecar),
        client,
        config.netuid,
        config.target.clone(),
    );

    let outcome = match runner.run().await {
        Ok(outcome) => outcome,
        Err(error) => {
            eprintln!("tera-validator: the round failed: {error}");
            return ExitCode::from(1);
        }
    };
    println!(
        "tera-validator: round {} task {}",
        outcome.round_id, outcome.task_id
    );
    println!(
        "tera-validator: signed round trip to {} at {} request_id {} in {} ms",
        outcome.endpoint.hotkey,
        outcome.endpoint.address,
        outcome.request_id,
        outcome.duration.as_millis()
    );

    let mut weights = BTreeMap::new();
    weights.insert(outcome.endpoint.hotkey.clone(), 1.0_f64);
    let result = setter.submit(&weights).await;
    if !result.ok {
        let code = result.error_code.unwrap_or_else(|| "unknown".to_string());
        if code == "RATE_LIMITED" {
            // The chain refuses a second set of weights before the rate limit has
            // passed; the round itself is through (section 6.6).
            println!(
                "tera-validator: set_weights skipped, the rate limit of the chain has not passed"
            );
            return ExitCode::SUCCESS;
        }
        eprintln!("tera-validator: set_weights failed: {code}");
        return ExitCode::from(1);
    }
    println!(
        "tera-validator: set_weights accepted at block {} for the hotkey {} with the version key {}",
        result
            .block
            .map_or_else(|| "unknown".to_string(), |block| block.to_string()),
        outcome.endpoint.hotkey,
        setter.scoring_version()
    );

    ExitCode::SUCCESS
}
