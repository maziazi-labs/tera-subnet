//! Validator binary: round runner, evaluator, miner client, store, and weight setter.
//!
//! Specification: Dokumentasi.md section 6.5, section 6.6, and section 8.4. Work lane: lane:sandbox and lane:chain. Built by CM-16, CM-20, CM-21.
//!
//! The validator runs one round: it reads the metagraph through its sidecar, it asks
//! every miner of the subnet, it measures the answers in the sandbox, it scores them,
//! it ratchets the champion of the task, it writes the record of the round, and it
//! submits the weights of the round through the sidecar.

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use blake2::Blake2b;
use blake2::digest::Digest;
use blake2::digest::consts::U32;
use tera_core::config::{deadline_block, round_id as round_of_block, task_for_round};
use tera_core::types::RoundRecord;
use tera_sandbox::{DockerSandbox, Sandbox};
use tera_sidecar_client::{Sidecar, UdsSidecar};
use tera_validator::config::ValidatorConfig;
use tera_validator::evaluator::Evaluator;
use tera_validator::miner_client::MinerClient;
use tera_validator::round::{ChainReader, RoundRunner, SidecarChain};
use tera_validator::store::Store;
use tera_validator::tasks::EmbeddedTasks;
use tera_validator::weights::{LOCAL_NETWORK, WeightSetter};

/// The time budget of the reader of the sandbox, in milliseconds.
const READER_TIMEOUT_MS: u32 = 30_000;

/// The lock of the tasks, embedded into the binary like the specifications.
const TASKS_LOCK: &str = include_str!("../../tera-tasks/lock.json");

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
        "tera-validator: sidecar ok, hotkey {}, sdk {}, network {}",
        ping.hotkey_ss58, ping.sdk_version, ping.network
    );

    let setter = Arc::new(WeightSetter::new(Arc::clone(&sidecar), config.netuid));
    if let Err(error) = setter.assert_ready().await {
        eprintln!("tera-validator: the chain would refuse the weights: {error}");
        return ExitCode::from(1);
    }
    println!(
        "tera-validator: validator ready, permit ok, scoring version {}",
        setter.scoring_version()
    );
    if ping.network == LOCAL_NETWORK {
        println!(
            "tera-validator: the network is {LOCAL_NETWORK}, so the commit-reveal of the weights does not gate the run"
        );
    }

    let chain: Arc<dyn ChainReader> = Arc::new(SidecarChain::new(Arc::clone(&sidecar)));
    let snapshot = match chain.snapshot(config.netuid, &[]).await {
        Ok(snapshot) => snapshot,
        Err(error) => {
            eprintln!("tera-validator: the chain did not answer: {error}");
            return ExitCode::from(1);
        }
    };
    let round_id = round_of_block(snapshot.block);
    let task_id = task_for_round(round_id);
    println!("tera-validator: the chain is in the round {round_id}, task {task_id}");

    let image = match sandbox_image(&config, task_id) {
        Ok(image) => image,
        Err(error) => {
            eprintln!("tera-validator: {error}");
            return ExitCode::from(2);
        }
    };
    let sandbox_image_digest = image_digest_of(&image);
    if sandbox_image_digest.is_empty() {
        report_unpinned_image(&image);
    }
    let sandbox: Arc<dyn Sandbox> = Arc::new(DockerSandbox::new(image, READER_TIMEOUT_MS));
    let evaluator = Arc::new(Evaluator::new(sandbox));

    let client = Arc::new(MinerClient::new(
        Arc::clone(&sidecar),
        config.allow_private_miners,
        request_budget(snapshot.block, round_id, config.miner_timeout_ms),
    ));
    let runner = RoundRunner::new(
        chain,
        client,
        evaluator,
        setter,
        Store::new(&config.store_dir),
        Arc::new(EmbeddedTasks::new()),
        config.netuid,
    )
    .with_owner_hotkey(config.owner_hotkey.clone())
    .with_digests(task_lock_digest(), sandbox_image_digest);

    let record = match runner.run(round_id).await {
        Ok(record) => record,
        Err(error) => {
            eprintln!("tera-validator: the round failed: {error}");
            return ExitCode::from(1);
        }
    };

    println!(
        "tera-validator: round {} task {} with {} answers",
        record.round_id,
        record.task_id,
        record.entries.len()
    );
    println!(
        "tera-validator: public seed {}, result seed {}",
        record.public_seed_hex, record.result_seed_hex
    );
    report(&record);

    ExitCode::SUCCESS
}

/// Tell what the round of the validator did.
fn report(record: &RoundRecord) {
    match record.champion_after.as_ref() {
        Some(champion) => println!(
            "tera-validator: the champion of the task {} holds {} rows since the round {}",
            champion.task_id, champion.r, champion.round_id
        ),
        None => println!("tera-validator: the task holds no champion"),
    }
    match record.submitted.as_ref() {
        Some(submitted) if submitted.ok => println!(
            "tera-validator: set_weights accepted at block {}",
            submitted
                .block
                .map_or_else(|| "unknown".to_string(), |block| block.to_string())
        ),
        Some(submitted) => println!(
            "tera-validator: set_weights refused: {}",
            submitted
                .error_code
                .clone()
                .unwrap_or_else(|| "unknown".to_string())
        ),
        None => println!("tera-validator: set_weights skipped"),
    }
    if record.late_start {
        println!("tera-validator: the validator started after the deadline block");
    }
}

/// The time budget of one request to a miner.
///
/// The section 6.6 asks for the time that is left until the deadline block of the round:
/// the miner has the rest of the collection window to answer. The budget of the operator
/// is the floor of it, so a request is never cut shorter than the operator asks for.
fn request_budget(block: u64, round_id: u64, miner_timeout_ms: u64) -> Duration {
    let window = tera_validator::round::collect_budget(block, deadline_block(round_id));
    window.max(Duration::from_millis(miner_timeout_ms))
}

/// Tell that the round cannot record a digest for the image it runs.
fn report_unpinned_image(image: &str) {
    eprintln!(
        "tera-validator: the image {image} is not pinned by a digest; the record leaves sandbox_image_digest empty"
    );
}

/// The digest of the lock file of the tasks: BLAKE2b-256 in 64 lowercase hex characters.
///
/// The lock file is embedded into the binary, so the digest names the lock the round
/// ran with (section 6.1).
fn task_lock_digest() -> String {
    use std::fmt::Write as _;

    let mut hasher = Blake2b::<U32>::new();
    hasher.update(TASKS_LOCK.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// The digest that pins an image reference: `sha256:` and 64 hex characters, or empty.
///
/// A local image reference carries no digest, and the round records no digest for it.
/// Resolving the default image from the task lock (section 8.8) is a later change; until
/// then an operator that wants a digest pins `PGFIN_SANDBOX_IMAGE` by digest.
fn image_digest_of(image: &str) -> String {
    match image.rsplit_once('@') {
        Some((_, digest)) if tera_sandbox::image::is_digest(digest) => digest.to_string(),
        _ => String::new(),
    }
}

/// The image of the sandbox of the round.
///
/// The operator may pin the image with `PGFIN_SANDBOX_IMAGE`; without it the image of
/// the family of the task is used, as the section 8.8 asks.
fn sandbox_image(config: &ValidatorConfig, task_id: &str) -> Result<String, String> {
    if let Some(image) = config.sandbox_image.as_ref() {
        return Ok(image.clone());
    }
    let family = tera_sandbox::family_of_task(task_id)
        .ok_or_else(|| format!("the task {task_id} has no family of images"))?;
    Ok(tera_sandbox::image::local_image_ref(family))
}

#[cfg(test)]
mod tests {
    use super::{image_digest_of, task_lock_digest};

    #[test]
    fn the_digest_of_the_lock_is_blake2b256_in_hex() {
        // The same value comes from `hashlib.blake2b(lock.json, digest_size=32).hexdigest()`.
        assert_eq!(
            task_lock_digest(),
            "4882c36e705ae822da20f69d32b8a59ea5c887e7e81f1c9d12f9c4edb1fe0b5d"
        );
    }

    #[test]
    fn an_image_digest_is_only_taken_from_a_pinned_reference() {
        let digest = format!("sha256:{}", "a".repeat(64));
        assert_eq!(
            image_digest_of(&format!("ghcr.io/owner/image@{digest}")),
            digest
        );
        assert_eq!(
            image_digest_of(&format!("ghcr.io/owner/image:tag@{digest}")),
            digest
        );
        assert_eq!(image_digest_of("tera-sandbox-tpch:local"), "");
        assert_eq!(image_digest_of("ghcr.io/owner/image:tag"), "");
        assert_eq!(image_digest_of("ghcr.io/owner/image@sha256:zz"), "");
    }
}
