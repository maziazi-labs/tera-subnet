//! The frozen vectors of the sampler (Dokumentasi.md section 8.3, decision D39).
//!
//! The vectors of `tests/golden/prng_vectors.json` were written by the reference of
//! `tooling/prototypes/prng/prng_reference.py`. Every row of them holds here, so that a change of
//! the sampler that moves a value fails the run.

use std::collections::BTreeSet;
use std::path::PathBuf;

use std::fmt::Write;

use serde_json::Value;
use tera_core::types::{DomainKind, ParamDomain, TaskSpec, Tier};
use tera_core::wire::ResultOrder;
use tera_tasks::prng::{Draws, SeedTag, SplitMix64, below, expand_chain_seed, seed32};
use tera_tasks::sampler::{ParamValue, sample_sets};

/// The vectors of the sampler.
fn vectors() -> Value {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/prng_vectors.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("the vectors {}: {error}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("the vectors {}: {error}", path.display()))
}

/// The bytes of a hexadecimal text.
fn hex_bytes(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the text {text} is not hexadecimal"
    );
    (0..text.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&text[index..index + 2], 16)
                .unwrap_or_else(|error| panic!("the text {text}: {error}"))
        })
        .collect()
}

/// The bytes of a hexadecimal text, 32 of them.
fn hex_seed(text: &str) -> [u8; 32] {
    let bytes = hex_bytes(text);
    assert_eq!(bytes.len(), 32, "the seed {text} is 32 bytes");
    let mut seed = [0_u8; 32];
    seed.copy_from_slice(&bytes);
    seed
}

/// The hexadecimal text of bytes.
fn hex_of(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(text, "{byte:02x}").expect("writing into a string does not fail");
    }
    text
}

/// A value of the vectors as the value of a TOML table.
fn toml_value(value: &Value) -> toml::Value {
    match value {
        Value::Bool(number) => toml::Value::Boolean(*number),
        Value::Number(number) => number.as_i64().map_or_else(
            || toml::Value::String(number.to_string()),
            toml::Value::Integer,
        ),
        Value::String(text) => toml::Value::String(text.clone()),
        Value::Array(items) => toml::Value::Array(items.iter().map(toml_value).collect()),
        Value::Object(entries) => {
            let mut table = toml::Table::new();
            for (key, item) in entries {
                table.insert(key.clone(), toml_value(item));
            }
            toml::Value::Table(table)
        }
        Value::Null => panic!("the vectors hold a null value"),
    }
}

/// The task of the vectors, with the domains the vectors write.
fn task_of(vectors: &Value, task_id: &str) -> TaskSpec {
    let domains = vectors["tasks"][task_id]
        .as_array()
        .unwrap_or_else(|| panic!("the vectors hold the task {task_id}"))
        .iter()
        .map(|domain| ParamDomain {
            name: domain["name"]
                .as_str()
                .expect("the name of the domain")
                .to_string(),
            kind: match domain["kind"].as_str().expect("the kind of the domain") {
                "choice" => DomainKind::Choice,
                "int_range" => DomainKind::IntRange,
                "date_range" => DomainKind::DateRange,
                "date_window" => DomainKind::DateWindow,
                "text_template" => DomainKind::TextTemplate,
                other => panic!("the kind {other} is unknown"),
            },
            spec: match toml_value(&domain["spec"]) {
                toml::Value::Table(table) => table,
                other => panic!("the domain holds {other}"),
            },
        })
        .collect();
    TaskSpec {
        task_id: task_id.to_string(),
        tier: Tier::Analytical,
        dataset_id: "vectors".to_string(),
        ddl: Vec::new(),
        query: String::new(),
        param_specs: Vec::new(),
        param_domains: domains,
        result_order: ResultOrder::Any,
        columns: Vec::new(),
        min_result_rows: 1,
        statement_timeout_ms: 5_000,
        allowed_functions: BTreeSet::new(),
    }
}

/// The draws of a test, scripted.
struct Scripted {
    /// The raw draws of the script.
    values: Vec<u64>,
    /// The index of the next draw.
    index: usize,
}

impl Draws for Scripted {
    fn next_u64(&mut self) -> u64 {
        let value = self.values[self.index];
        self.index += 1;
        value
    }
}

/// The sampler draws the values the vectors hold, every set of every task.
#[test]
fn the_vectors_hold_the_sampler_values() {
    let vectors = vectors();
    let sets = vectors["sets"].as_array().expect("the sets");
    assert!(!sets.is_empty(), "the vectors hold the sets");
    for set in sets {
        let task_id = set["task_id"].as_str().expect("the task of the set");
        let tag = SeedTag::from_bytes(set["tag"].as_str().expect("the tag of the set").as_bytes())
            .unwrap_or_else(|| panic!("the tag of the set is known"));
        let seed = hex_seed(
            vectors["seeds"][set["seed"].as_str().expect("the seed of the set")]
                .as_str()
                .expect("the seed"),
        );
        let set_index = u32::try_from(set["set_index"].as_u64().expect("the index of the set"))
            .expect("the index of the set fits in a u32");
        let spec = task_of(&vectors, task_id);
        let sampled = sample_sets(&spec, tag, &seed, set_index);
        let expected = set["values"].as_object().expect("the values of the set");
        assert_eq!(
            sampled.values.len(),
            expected.len(),
            "the set {task_id} at {set_index} holds every domain"
        );
        for (name, value) in expected {
            let drawn = sampled
                .value(name)
                .unwrap_or_else(|| panic!("the set holds the domain {name}"));
            match value {
                Value::Number(number) => assert_eq!(
                    drawn,
                    &ParamValue::Integer(number.as_i64().expect("the number of the value")),
                    "the domain {name} of the set {task_id} at {set_index}"
                ),
                Value::String(text) => assert_eq!(
                    drawn.to_text(),
                    *text,
                    "the domain {name} of the set {task_id} at {set_index}"
                ),
                Value::Array(days) => {
                    let days: Vec<String> = days
                        .iter()
                        .map(|day| day.as_str().expect("the day of the window").to_string())
                        .collect();
                    assert_eq!(
                        drawn.to_text(),
                        format!("{}/{}", days[0], days[1]),
                        "the domain {name} of the set {task_id} at {set_index}"
                    );
                }
                other => panic!("the value {other} is unknown"),
            }
        }
    }
}

/// The seed of a set is the hash of the vectors.
#[test]
fn the_vectors_hold_the_seed32_rows() {
    let vectors = vectors();
    let rows = vectors["seed32"].as_array().expect("the seed32 rows");
    assert!(!rows.is_empty(), "the vectors hold the rows");
    for row in rows {
        let tag = SeedTag::from_bytes(row["tag"].as_str().expect("the tag of the row").as_bytes())
            .unwrap_or_else(|| panic!("the tag of the row is known"));
        let seed = hex_seed(
            vectors["seeds"][row["seed"].as_str().expect("the seed of the row")]
                .as_str()
                .expect("the seed"),
        );
        let set_index = u32::try_from(row["set_index"].as_u64().expect("the index of the row"))
            .expect("the index of the row fits in a u32");
        let drawn = seed32(
            tag,
            &seed,
            row["task_id"].as_str().expect("the task"),
            set_index,
        );
        assert_eq!(
            hex_bytes(&hex_of(&drawn)),
            hex_bytes(row["seed32"].as_str().expect("the seed of the row")),
            "the seed of the row {row:?}"
        );
        let mut state = [0_u8; 8];
        state.copy_from_slice(&drawn[..8]);
        assert_eq!(
            format!("0x{:016x}", u64::from_be_bytes(state)),
            row["initial_state"].as_str().expect("the state of the row"),
            "the state of the row {row:?}"
        );
    }
}

/// The generator draws the numbers the vectors hold.
#[test]
fn the_vectors_hold_the_splitmix64_rows() {
    let vectors = vectors();
    let rows = vectors["splitmix64_raw"].as_array().expect("the raw rows");
    assert!(!rows.is_empty(), "the vectors hold the rows");
    for row in rows {
        let state = u64::from_str_radix(
            row["state"]
                .as_str()
                .expect("the state of the row")
                .trim_start_matches("0x"),
            16,
        )
        .expect("the state of the row is hexadecimal");
        let mut generator = SplitMix64::new(state);
        let outputs = row["outputs"].as_array().expect("the outputs of the row");
        for output in outputs {
            let drawn = generator.next_u64();
            assert_eq!(
                format!("0x{drawn:016x}"),
                output.as_str().expect("the output of the row"),
                "the output of the row {row:?}"
            );
        }
    }
}

/// The rejection sampling of the reference holds the vectors.
#[test]
fn the_vectors_hold_the_below_rows() {
    let vectors = vectors();
    let rows = vectors["below"].as_array().expect("the below rows");
    assert!(!rows.is_empty(), "the vectors hold the rows");
    for row in rows {
        let bound = row["n"].as_u64().expect("the bound of the row");
        let raw = row["raw_sequence"]
            .as_array()
            .expect("the raw sequence of the row")
            .iter()
            .map(|value| {
                u64::from_str_radix(
                    value
                        .as_str()
                        .expect("the raw draw")
                        .trim_start_matches("0x"),
                    16,
                )
                .expect("the raw draw is hexadecimal")
            })
            .collect();
        let mut draws = Scripted {
            values: raw,
            index: 0,
        };
        let sampled = below(&mut draws, bound);
        assert_eq!(
            sampled,
            row["expected"].as_u64().expect("the expected of the row"),
            "the row {row:?}"
        );
        assert_eq!(
            draws.index,
            usize::try_from(
                row["draws_consumed"]
                    .as_u64()
                    .expect("the draws of the row")
            )
            .expect("the draws of the row fit in a usize"),
            "the row {row:?}"
        );
    }
}

/// The chain seed of the vectors expands into the seed of the sampler.
#[test]
fn the_vectors_hold_the_seed_expansion_rows() {
    let vectors = vectors();
    let rows = vectors["seed_expansion"]
        .as_array()
        .expect("the expansion rows");
    assert!(!rows.is_empty(), "the vectors hold the rows");
    for row in rows {
        let chain = hex_bytes(row["chain_seed"].as_str().expect("the chain seed"));
        assert_eq!(chain.len(), 16, "a chain seed is 16 bytes");
        let mut seed = [0_u8; 16];
        seed.copy_from_slice(&chain);
        let expanded = expand_chain_seed(&seed);
        assert_eq!(
            hex_bytes(&hex_of(&expanded)),
            hex_bytes(row["seed32raw"].as_str().expect("the seed32raw of the row")),
            "the row {row:?}"
        );
    }
}
