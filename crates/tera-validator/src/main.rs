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
use tera_sandbox::{DockerSandbox, Sandbox, SandboxImage};
use tera_sidecar_client::{Sidecar, UdsSidecar};
use tera_tasks::TaskLock;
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
    let config = read_config();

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

    let resolved = match sandbox_image(&config, task_id) {
        Ok(image) => image,
        Err(error) => {
            eprintln!("tera-validator: {error}");
            return ExitCode::from(2);
        }
    };
    if resolved.digest.is_empty() {
        report_unpinned_image(&resolved.reference);
    }
    let sandbox: Arc<dyn Sandbox> = Arc::new(DockerSandbox::new(
        resolved.reference.clone(),
        READER_TIMEOUT_MS,
    ));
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
    .with_digests(task_lock_digest(), resolved.digest);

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

/// Read the configuration from the environment and the arguments of the command line.
fn read_config() -> ValidatorConfig {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match ValidatorConfig::from_env_with_args(&args) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("tera-validator: {error}");
            std::process::exit(2);
        }
    }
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
fn image_digest_of(image: &str) -> String {
    match image.rsplit_once('@') {
        Some((_, digest)) if tera_sandbox::image::is_digest(digest) => digest.to_string(),
        _ => String::new(),
    }
}

/// The image of the sandbox of the round: its reference and the digest that pins it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ResolvedImage {
    /// The reference of the image, with the digest when it is pinned.
    reference: String,
    /// The digest of the image, or empty when the reference carries none.
    digest: String,
}

impl ResolvedImage {
    /// The image of a pinned lock entry.
    fn from_sandbox_image(image: &SandboxImage) -> Self {
        Self {
            reference: image.image_ref(),
            digest: image.digest.clone(),
        }
    }

    /// The image of an override of the operator.
    fn from_override(reference: &str) -> Self {
        Self {
            reference: reference.to_string(),
            digest: image_digest_of(reference),
        }
    }
}

/// The lock of the tasks, read from its JSON text.
///
/// # Errors
///
/// Returns a message when the text is not a lock file.
fn task_lock_of(text: &str) -> Result<TaskLock, String> {
    serde_json::from_str::<TaskLock>(text)
        .map_err(|error| format!("the lock of the tasks is not valid: {error}"))
}

/// Whether two architecture names name the same architecture.
///
/// The lock records `uname -m` of the machine the anchor was measured on, and the host
/// is spelled as `std::env::consts::ARCH`, so `arm64` and `aarch64` (and `amd64` and
/// `x86_64`) name the same architecture.
fn same_arch(first: &str, second: &str) -> bool {
    normalized_arch(first) == normalized_arch(second)
}

/// The architecture name without the spelling differences between `uname -m` and Rust.
fn normalized_arch(arch: &str) -> &str {
    match arch {
        "arm64" | "arm64e" | "aarch64" => "aarch64",
        "amd64" | "x64" | "x86_64" => "x86_64",
        other => other,
    }
}

/// Check the architecture of the host against the architecture of the lock (section 8.5).
///
/// # Errors
///
/// Returns a message when the host is another architecture and `allow_arch_mismatch` is
/// false.
fn check_arch(lock_arch: &str, host_arch: &str, allow_arch_mismatch: bool) -> Result<(), String> {
    if allow_arch_mismatch || same_arch(lock_arch, host_arch) {
        return Ok(());
    }
    Err(format!(
        "the lock was measured on {lock_arch}, the host is {host_arch}; start with --allow-arch-mismatch to run anyway (development only)"
    ))
}

/// The image of a task, taken from its entry in the lock of the tasks (section 8.8).
///
/// The entry names the family, the digest, and the architecture the anchor was measured
/// on. The image is refused when the family, the digest, or the PostgreSQL version does
/// not meet the specification, and when the host is another architecture than the lock,
/// unless `allow_arch_mismatch` is set (section 8.5, development only).
///
/// # Errors
///
/// Returns a message when the task has no entry in the lock, when its image is not valid,
/// or when the architecture of the host differs from the lock.
fn lock_image(
    lock: &TaskLock,
    task_id: &str,
    host_arch: &str,
    allow_arch_mismatch: bool,
) -> Result<SandboxImage, String> {
    let entry = lock
        .tasks
        .get(task_id)
        .ok_or_else(|| format!("the task {task_id} has no entry in the lock of the tasks"))?;
    let image = SandboxImage {
        family: entry.family.clone(),
        digest: entry.image_digest.clone(),
        postgres_version: entry.postgres_version,
        arch: entry.arch.clone(),
    };
    image
        .validate()
        .map_err(|error| format!("the image of the task {task_id} is not valid: {error}"))?;
    check_arch(&entry.arch, host_arch, allow_arch_mismatch)
        .map_err(|error| format!("the image of the task {task_id} cannot run here: {error}"))?;
    Ok(image)
}

/// The image of the sandbox of the round.
///
/// The image of the task comes from its entry in the embedded lock (section 8.8). The
/// operator may override it with `PGFIN_SANDBOX_IMAGE` for development; the override
/// skips the lock and its architecture check and prints a warning.
///
/// # Errors
///
/// Returns a message when the lock cannot be read, when the task is not in the lock, when
/// the image of the task is not valid, or when the architecture of the host differs from
/// the lock.
fn sandbox_image(config: &ValidatorConfig, task_id: &str) -> Result<ResolvedImage, String> {
    if let Some(reference) = config.sandbox_image.as_ref() {
        eprintln!(
            "tera-validator: warning: PGFIN_SANDBOX_IMAGE is set to {reference}; it overrides the image and the architecture of the lock of the tasks (development only)"
        );
        return Ok(ResolvedImage::from_override(reference));
    }
    let lock = task_lock_of(TASKS_LOCK)?;
    let image = lock_image(
        &lock,
        task_id,
        std::env::consts::ARCH,
        config.allow_arch_mismatch,
    )?;
    Ok(ResolvedImage::from_sandbox_image(&image))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tera_sandbox::family_of_task;
    use tera_validator::config::ValidatorConfig;

    use super::{
        TASKS_LOCK, check_arch, image_digest_of, lock_image, same_arch, sandbox_image,
        task_lock_digest, task_lock_of,
    };

    /// The five tasks of the subnet.
    const TASKS: [&str; 5] = [
        "tpch_q09_profit_measure",
        "tpch_q18_large_volume",
        "job_17a_multi_join",
        "oss_supabase_audit_filter",
        "oss_django_orm_pagination",
    ];

    /// The configuration of a validator with only the image of the sandbox set.
    fn config_with_override(reference: Option<&str>) -> ValidatorConfig {
        ValidatorConfig {
            network: "test".to_string(),
            netuid: 1,
            socket_path: PathBuf::from("/tmp/sidecar.sock"),
            target: None,
            allow_private_miners: false,
            miner_timeout_ms: 30_000,
            owner_hotkey: None,
            store_dir: PathBuf::from("/tmp/store"),
            sandbox_image: reference.map(ToString::to_string),
            allow_arch_mismatch: false,
        }
    }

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

    #[test]
    fn lock_image_of_every_task_comes_from_the_embedded_lock() {
        let lock = task_lock_of(TASKS_LOCK).expect("the embedded lock is valid");
        assert_eq!(lock.tasks.len(), TASKS.len());
        for task_id in TASKS {
            let entry = lock
                .tasks
                .get(task_id)
                .unwrap_or_else(|| panic!("the task {task_id} is in the lock"));
            let family = family_of_task(task_id)
                .unwrap_or_else(|| panic!("the task {task_id} has a family"));
            assert_eq!(entry.family, family);
            let image = lock_image(&lock, task_id, &entry.arch, false)
                .unwrap_or_else(|error| panic!("the image of {task_id} resolves: {error}"));
            assert_eq!(image.family, family);
            assert_eq!(image.digest, entry.image_digest);
            assert_eq!(image.arch, entry.arch);
            assert_eq!(
                image.image_ref(),
                format!(
                    "ghcr.io/maziazi-labs/tera-subnet-sandbox-{family}@{}",
                    entry.image_digest
                )
            );
        }
    }

    #[test]
    fn lock_image_refuses_a_task_without_an_entry() {
        let lock = task_lock_of(TASKS_LOCK).expect("the embedded lock is valid");
        let error = lock_image(&lock, "tpch_q00_nothing", "x86_64", false)
            .expect_err("an unknown task has no image");
        assert!(error.contains("tpch_q00_nothing"), "{error}");
    }

    #[test]
    fn lock_image_refuses_a_wrong_architecture() {
        let lock = task_lock_of(TASKS_LOCK).expect("the embedded lock is valid");
        let arch = lock.tasks["tpch_q09_profit_measure"].arch.clone();
        let other = if arch == "aarch64" {
            "x86_64"
        } else {
            "aarch64"
        };
        let error = lock_image(&lock, "tpch_q09_profit_measure", other, false)
            .expect_err("another architecture is refused");
        assert!(error.contains(&arch), "{error}");
        assert!(error.contains(other), "{error}");
        assert!(error.contains("--allow-arch-mismatch"), "{error}");
    }

    #[test]
    fn lock_image_allows_a_wrong_architecture_with_the_flag() {
        let lock = task_lock_of(TASKS_LOCK).expect("the embedded lock is valid");
        let arch = lock.tasks["job_17a_multi_join"].arch.clone();
        let other = if arch == "aarch64" {
            "x86_64"
        } else {
            "aarch64"
        };
        let image = lock_image(&lock, "job_17a_multi_join", other, true)
            .expect("the flag lets the validator start");
        assert_eq!(image.family, "job");
        assert_eq!(image.arch, arch);
    }

    #[test]
    fn lock_image_treats_arm64_and_aarch64_as_the_same_architecture() {
        assert!(check_arch("aarch64", "arm64", false).is_ok());
        assert!(check_arch("x86_64", "aarch64", false).is_err());
        assert!(same_arch("x86_64", "amd64"));
    }

    #[test]
    fn lock_image_override_replaces_the_lock_image() {
        let digest = format!("sha256:{}", "b".repeat(64));
        let reference = format!("ghcr.io/maziazi-labs/tera-subnet-sandbox-tpch@{digest}");
        let config = config_with_override(Some(&reference));
        let resolved = sandbox_image(&config, "tpch_q09_profit_measure")
            .expect("the override resolves without the lock");
        assert_eq!(resolved.reference, reference);
        assert_eq!(resolved.digest, digest);
    }

    #[test]
    fn lock_image_override_without_a_digest_records_no_digest() {
        let config = config_with_override(Some("tera-sandbox-tpch:local"));
        let resolved = sandbox_image(&config, "tpch_q09_profit_measure")
            .expect("the override resolves without the lock");
        assert_eq!(resolved.reference, "tera-sandbox-tpch:local");
        assert_eq!(resolved.digest, "");
    }
}
