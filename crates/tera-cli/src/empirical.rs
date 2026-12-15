//! The harness of the three arms of the comparison (Dokumentasi.md section 13.3).
//!
//! Specification: Dokumentasi.md section 13.3, section 5.7, and decision D28.
//! Work lane: lane:sql. Built by CM-23 (#23).
//!
//! The command line of the harness is `tera-finops empirical`. It runs the three arms of
//! section 13.3 on the same tasks, at the same total token budget, and writes the file
//! `benchmarks/results.json` that the portal reads.
//!
//! The run is resumable: every task writes its own file under `benchmarks/empirical/runs`,
//! so a run that the runner of GitHub Actions stops never loses the tasks it already
//! measured. The plan of the run is pre-registered in `benchmarks/empirical/PLAN.md`, and
//! the harness never changes it.

mod arms;
mod harness;
mod measure;
mod model;
mod results;
mod stats;

use std::process::ExitCode;

use crate::options::{self, Options};

/// The tasks of the run, when the caller names none.
///
/// The two tasks are the Must tasks of section 13.3.
pub const DEFAULT_TASKS: [&str; 2] = ["tpch_q18_large_volume", "oss_django_orm_pagination"];

/// The tokens every arm of the run may spend.
pub const DEFAULT_BUDGET_TOKENS: u64 = 24_000;

/// The miners of arm 3, when the caller names none.
///
/// Section 13.3 asks for five miners and for ten miners; the workflow of the run does both.
pub const DEFAULT_MINERS: u32 = 5;

/// The endpoint of the free tier of Gemini.
pub const GEMINI_URL: &str =
    "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions";

/// The endpoint of the free plan of Groq.
pub const GROQ_URL: &str = "https://api.groq.com/openai/v1/chat/completions";

/// The model of the free tier of Gemini.
pub const GEMINI_MODEL: &str = "gemini-2.5-flash";

/// The model of the free plan of Groq.
pub const GROQ_MODEL: &str = "llama-3.3-70b-versatile";

/// The seed of the chain of the run, when the caller names none.
///
/// The seed is pre-registered in `benchmarks/empirical/PLAN.md`, so the sets of the
/// parameters of every run of the plan are the same.
pub const DEFAULT_CHAIN_SEED: [u8; 16] = [
    0x54, 0x45, 0x52, 0x41, 0x2d, 0x53, 0x55, 0x42, 0x4e, 0x45, 0x54, 0x2d, 0x32, 0x33, 0x21, 0x01,
];

/// The flags the subcommand knows.
const FLAGS: [&str; 17] = [
    "tasks",
    "specs-dir",
    "out",
    "runs-dir",
    "budget-tokens",
    "miners",
    "provider",
    "model",
    "base-url",
    "api-key",
    "price-per-million",
    "chain-seed",
    "image",
    "image-digest",
    "fake",
    "dry-run",
    "help",
];

/// The run of the harness, as the command line asks for it.
#[derive(Debug, Clone)]
pub struct Config {
    /// The tasks of the run.
    pub tasks: Vec<String>,
    /// The directory of the specs of the tasks.
    pub specs_dir: std::path::PathBuf,
    /// The file of the results.
    pub out: std::path::PathBuf,
    /// The directory of the files of the resume.
    pub runs_dir: std::path::PathBuf,
    /// The tokens every arm may spend.
    pub budget_tokens: u64,
    /// The miners of arm 3.
    pub miners: u32,
    /// The provider of the model.
    pub provider: String,
    /// The model of the run.
    pub model: String,
    /// The endpoint of the provider.
    pub base_url: String,
    /// The key of the provider.
    pub api_key: String,
    /// The price of a million tokens, in US dollars.
    pub price_per_million: f64,
    /// The seed of the chain of the run.
    pub chain_seed: [u8; 16],
    /// The image of the sandbox, when the caller names one.
    pub image: String,
    /// The digest of the image of the sandbox, when the caller names one.
    pub image_digest: String,
    /// Whether the run answers without a key and without a container.
    pub fake: bool,
    /// Whether the run only writes the plan of the run.
    pub dry_run: bool,
}

impl Config {
    /// Read the run of the harness from the command line.
    ///
    /// # Errors
    ///
    /// Returns the reason of the refusal when a flag is unknown, when a value is not a
    /// number, or when the seed is not sixteen bytes of hexadecimal.
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let options = Options::parse(args);
        if let Some(unknown) = options.unknown(&FLAGS) {
            return Err(format!("the flag --{unknown} is not known"));
        }
        let tasks: Vec<String> = match options.value("tasks") {
            Some(list) => list
                .split(',')
                .map(str::trim)
                .filter(|task| !task.is_empty())
                .map(str::to_string)
                .collect(),
            None => DEFAULT_TASKS
                .iter()
                .map(|task| (*task).to_string())
                .collect(),
        };
        if tasks.is_empty() {
            return Err("the run needs at least one task".to_string());
        }
        let provider = match options.value("provider") {
            Some(name) => name.to_string(),
            None => default_provider(),
        };
        let model = match options.value("model") {
            Some(name) => name.to_string(),
            None => default_model(&provider).to_string(),
        };
        let base_url = match options.value("base-url") {
            Some(url) => url.to_string(),
            None => default_url(&provider).to_string(),
        };
        let api_key = api_key_of(options.value("api-key"), &provider);
        Ok(Self {
            tasks,
            specs_dir: path_of(options.value("specs-dir"), "crates/tera-tasks/specs"),
            out: path_of(options.value("out"), "benchmarks/results.json"),
            runs_dir: path_of(options.value("runs-dir"), "benchmarks/empirical/runs"),
            budget_tokens: number_of(options.value("budget-tokens"), DEFAULT_BUDGET_TOKENS)?,
            miners: number_of(options.value("miners"), DEFAULT_MINERS)?,
            provider,
            model,
            base_url,
            api_key,
            price_per_million: price_of(options.value("price-per-million"))?,
            chain_seed: seed_of(options.value("chain-seed"))?,
            image: options.value("image").unwrap_or_default().to_string(),
            image_digest: options
                .value("image-digest")
                .unwrap_or_default()
                .to_string(),
            fake: options.has("fake"),
            dry_run: options.has("dry-run"),
        })
    }
}

/// Run the harness.
///
/// The command line of the harness is `tera-finops empirical`.
pub fn run(args: &[String]) -> ExitCode {
    if options::wants_help(args) {
        print_help();
        return ExitCode::SUCCESS;
    }
    let config = match Config::parse(args) {
        Ok(config) => config,
        Err(detail) => {
            eprintln!("tera-finops empirical: {detail}");
            print_help();
            return ExitCode::from(2);
        }
    };
    match harness::execute(&config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tera-finops empirical: {error}");
            ExitCode::from(1)
        }
    }
}

/// The help of the subcommand.
fn print_help() {
    println!("tera-finops empirical: the three arms of the comparison of section 13.3.");
    println!();
    println!("Usage:");
    println!("  tera-finops empirical [--tasks <ID,ID>] [--budget-tokens <N>] [--miners <N>]");
    println!("                       [--provider <NAME>] [--model <ID>] [--base-url <URL>]");
    println!("                       [--api-key <KEY>] [--price-per-million <USD>]");
    println!(
        "                       [--chain-seed <HEX>] [--image <IMAGE>] [--image-digest <SHA256>]"
    );
    println!("                       [--fake] [--dry-run]");
    println!();
    println!("Options:");
    println!("  --tasks <ID,ID>          the tasks of the run; the default is the two Must tasks");
    println!("  --specs-dir <PATH>       the directory of the specs of the tasks");
    println!(
        "  --out <PATH>             the file of the results; the default is benchmarks/results.json"
    );
    println!("  --runs-dir <PATH>        the directory of the files of the resume");
    println!("  --budget-tokens <N>      the tokens every arm may spend; the default is 24000");
    println!("  --miners <N>             the miners of arm 3; the default is 5");
    println!("  --provider <NAME>        the provider of the model: gemini or groq");
    println!("  --model <ID>             the model of the run; one model serves the three arms");
    println!("  --base-url <URL>         the endpoint of the provider");
    println!("  --api-key <KEY>          the key of the provider; the environment holds it too");
    println!("  --price-per-million <USD> the price of a million tokens; the default is 0");
    println!("  --chain-seed <HEX>       the seed of the chain of the run, sixteen bytes");
    println!("  --image <IMAGE>          the image of the sandbox of the run");
    println!(
        "  --image-digest <SHA256>  the digest of the image, or a list of family=digest pairs"
    );
    println!("  --fake                   answer without a key and without a container");
    println!("  --dry-run                write the plan of the run and stop");
}

/// The path of a flag, or the default of the flag.
fn path_of(value: Option<&str>, default: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(value.unwrap_or(default))
}

/// The number of a flag, or the default of the flag.
fn number_of<T>(value: Option<&str>, default: T) -> Result<T, String>
where
    T: std::str::FromStr,
{
    match value {
        Some(text) => text
            .parse::<T>()
            .map_err(|_| format!("the value {text} is not a number")),
        None => Ok(default),
    }
}

/// The price of a million tokens.
fn price_of(value: Option<&str>) -> Result<f64, String> {
    match value {
        Some(text) => text
            .parse::<f64>()
            .map_err(|_| format!("the value {text} is not a price")),
        None => Ok(0.0),
    }
}

/// The seed of the chain of the run, as sixteen bytes of hexadecimal.
fn seed_of(value: Option<&str>) -> Result<[u8; 16], String> {
    let Some(text) = value else {
        return Ok(DEFAULT_CHAIN_SEED);
    };
    if text.len() != 32 || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("the seed of the chain is sixteen bytes of hexadecimal".to_string());
    }
    let mut seed = [0_u8; 16];
    for (index, byte) in seed.iter_mut().enumerate() {
        let part = &text[index * 2..index * 2 + 2];
        *byte = u8::from_str_radix(part, 16)
            .map_err(|_| format!("the seed {text} is not hexadecimal"))?;
    }
    Ok(seed)
}

/// The provider of the model, when the caller names none.
///
/// The free tier of Gemini is the primary provider of decision D28, and the free plan of
/// Groq is the fallback.
fn default_provider() -> String {
    if std::env::var("GEMINI_API_KEY").is_ok() {
        "gemini".to_string()
    } else if std::env::var("GROQ_API_KEY").is_ok() {
        "groq".to_string()
    } else {
        "gemini".to_string()
    }
}

/// The model of a provider, when the caller names none.
fn default_model(provider: &str) -> &'static str {
    match provider {
        "groq" => GROQ_MODEL,
        _ => GEMINI_MODEL,
    }
}

/// The endpoint of a provider, when the caller names none.
fn default_url(provider: &str) -> &'static str {
    match provider {
        "groq" => GROQ_URL,
        _ => GEMINI_URL,
    }
}

/// The key of the provider, when the caller names none.
fn api_key_of(value: Option<&str>, provider: &str) -> String {
    if let Some(key) = value {
        return key.to_string();
    }
    let name = match provider {
        "groq" => "GROQ_API_KEY",
        _ => "GEMINI_API_KEY",
    };
    std::env::var(name).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::Config;

    /// The arguments of the command line, as a vector.
    fn args_of(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_string()).collect()
    }

    #[test]
    fn the_empirical_fake_flag_does_not_eat_the_flag_that_follows_it() {
        let config = Config::parse(&args_of(&[
            "--fake",
            "--runs-dir",
            "/tmp/runs",
            "--out",
            "/tmp/results.json",
        ]))
        .expect("the flags are known");
        assert!(config.fake, "the run is the run of the tests");
        assert_eq!(
            config.runs_dir,
            std::path::PathBuf::from("/tmp/runs"),
            "the directory of the resume is the one of the caller"
        );
        assert_eq!(
            config.out,
            std::path::PathBuf::from("/tmp/results.json"),
            "the file of the results is the one of the caller"
        );
    }

    #[test]
    fn the_empirical_run_refuses_a_flag_that_it_does_not_know() {
        let refusal =
            Config::parse(&args_of(&["--minerss", "5"])).expect_err("the flag is refused");
        assert!(
            refusal.contains("minerss"),
            "the refusal names the flag: {refusal}"
        );
    }

    #[test]
    fn the_empirical_seed_of_the_chain_is_sixteen_bytes() {
        let config = Config::parse(&args_of(&[
            "--chain-seed",
            "544552412d5355424e45542d32332101",
        ]))
        .expect("the seed is hexadecimal");
        assert_eq!(config.chain_seed[0], 0x54, "the seed starts with a T");
        assert_eq!(config.chain_seed[15], 0x01, "the seed ends with the byte 1");
    }

    #[test]
    fn the_empirical_seed_of_the_chain_refuses_a_short_one() {
        let refusal =
            Config::parse(&args_of(&["--chain-seed", "5445"])).expect_err("the seed is refused");
        assert!(
            refusal.contains("sixteen bytes"),
            "the refusal names the rule: {refusal}"
        );
    }

    #[test]
    fn the_empirical_seed_of_the_chain_refuses_a_seed_that_is_not_hexadecimal() {
        let seed = format!("{}ab", "€".repeat(10));
        assert_eq!(seed.len(), 32, "the seed of the test has thirty two bytes");
        let refusal =
            Config::parse(&args_of(&["--chain-seed", &seed])).expect_err("the seed is refused");
        assert!(
            refusal.contains("sixteen bytes"),
            "the refusal names the rule: {refusal}"
        );
    }
}
