//! The `anonymize` subcommand: the anonymisation of a statement of a customer.
//!
//! Specification: Dokumentasi.md section 6.4 and section 9.1. Work lane: lane:sql. Built by CM-17.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};
use tera_sql::anonymize::{AnonymizedBundle, TokenMap, anonymize, split_statements};
use tera_sql::types::Literal;

use crate::options::{self, Options};

/// The length of the salt of one run.
const SALT_BYTES: usize = 32;

/// Run the subcommand.
pub fn run(args: &[String]) -> ExitCode {
    if options::wants_help(args) {
        print_help();
        return ExitCode::SUCCESS;
    }
    let options = Options::parse(args);
    if let Some(unknown) = options.unknown(&["query", "ddl", "out", "mapping-out"]) {
        eprintln!("tera-finops anonymize: unknown option --{unknown}");
        return ExitCode::from(2);
    }
    let (Some(query_path), Some(out_path)) = (options.value("query"), options.value("out")) else {
        eprintln!("tera-finops anonymize: the options --query and --out are needed");
        print_help();
        return ExitCode::from(2);
    };
    let query = match read(query_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("tera-finops anonymize: {error}");
            return ExitCode::from(1);
        }
    };
    let ddl = match options.value("ddl") {
        Some(path) => match read(path) {
            Ok(text) => split_statements(&text),
            Err(error) => {
                eprintln!("tera-finops anonymize: {error}");
                return ExitCode::from(1);
            }
        },
        None => Vec::new(),
    };
    let salt = match salt() {
        Ok(salt) => salt,
        Err(error) => {
            eprintln!("tera-finops anonymize: {error}");
            return ExitCode::from(1);
        }
    };
    let bundle = match anonymize(&ddl, &query, &salt) {
        Ok(bundle) => bundle,
        Err(error) => {
            eprintln!("tera-finops anonymize: {}: {error}", error.code());
            return ExitCode::from(1);
        }
    };
    if let Err(error) = write(out_path, &bundle_json(&bundle)) {
        eprintln!("tera-finops anonymize: {error}");
        return ExitCode::from(1);
    }
    if let Some(path) = options.value("mapping-out")
        && let Err(error) = write(path, &map_json(&bundle))
    {
        eprintln!("tera-finops anonymize: {error}");
        return ExitCode::from(1);
    }
    println!(
        "tera-finops anonymize: the bundle of {} is written to {out_path}, with {} parameters",
        bundle.query,
        bundle.param_specs.len()
    );
    ExitCode::SUCCESS
}

/// The help of the subcommand.
fn print_help() {
    println!("tera-finops anonymize: the anonymisation of a statement of a customer.");
    println!();
    println!("Usage:");
    println!(
        "  tera-finops anonymize --query <PATH> [--ddl <PATH>] --out <BUNDLE_JSON> [--mapping-out <TOKEN_MAP_JSON>]"
    );
    println!();
    println!("Options:");
    println!("  --query <PATH>       the statement of the customer");
    println!("  --ddl <PATH>         the DDL of the statement; its statements are anonymised too");
    println!("  --out <BUNDLE_JSON>  the file of the anonymised bundle");
    println!("  --mapping-out <TOKEN_MAP_JSON>  the file of the map of the tokens");
    println!();
    println!("The bundle holds the anonymised statement and the signature of its parameters.");
    println!("The map of the tokens holds the names of the customer, and the values of the");
    println!("parameters hold its constants, so they never leave the machine.");
}

/// The bundle of the anonymisation, as JSON.
///
/// The bundle is the artefact that travels, so it holds the anonymised statement and the
/// signature of its parameters, and nothing else: the names of the customer and the values of
/// its constants stay on the machine of the customer, in the file of the map of the tokens.
fn bundle_json(bundle: &AnonymizedBundle) -> Value {
    let specs: Vec<Value> = bundle
        .param_specs
        .iter()
        .map(|spec| serde_json::to_value(spec).unwrap_or(Value::Null))
        .collect();
    json!({
        "ddl": bundle.ddl,
        "query": bundle.query,
        "param_specs": specs,
    })
}

/// The map of the tokens and the values of the parameters, as JSON.
///
/// Both hold the customer, so both stay on the machine of the customer.
fn map_json(bundle: &AnonymizedBundle) -> Value {
    let mut map = bundle.mapping.to_json();
    let values: BTreeMap<&str, Value> = bundle
        .local_params
        .iter()
        .flat_map(|set| set.values.iter())
        .map(|(name, value)| (name.as_str(), literal_json(value)))
        .collect();
    if let Some(object) = map.as_object_mut() {
        object.insert("params".to_string(), json!({ "values": values }));
    }
    map
}

/// The value of a parameter, as JSON.
fn literal_json(value: &Literal) -> Value {
    match value {
        Literal::Integer(number) => json!({ "integer": number }),
        Literal::Float(text) => json!({ "float": text }),
        Literal::Text(text) => json!({ "text": text }),
        Literal::Boolean(flag) => json!({ "boolean": flag }),
        Literal::Null => json!({ "null": true }),
    }
}

/// The salt of the run, read from the random source of the machine.
fn salt() -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    let mut bytes = vec![0_u8; SALT_BYTES];
    let mut file = std::fs::File::open("/dev/urandom")
        .map_err(|error| format!("the random source of the machine is not readable: {error}"))?;
    file.read_exact(&mut bytes)
        .map_err(|error| format!("the random source of the machine is not readable: {error}"))?;
    Ok(bytes)
}

/// Read a file of the customer.
fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map_err(|error| format!("the file {path} is not readable: {error}"))
}

/// Write a file of the customer.
fn write(path: &str, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|error| format!("the file {path} is not writable: {error}"))?;
    std::fs::write(Path::new(path), format!("{text}\n"))
        .map_err(|error| format!("the file {path} is not writable: {error}"))
}

/// The map of the tokens, read from a file of the customer.
pub fn read_map(path: &str) -> Result<TokenMap, String> {
    let text = read(path)?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|error| format!("the file {path} does not hold a map of the tokens: {error}"))?;
    let value = value.get("mapping").cloned().unwrap_or(value);
    TokenMap::from_json(&value)
        .map_err(|error| format!("the file {path} does not hold a map: {error}"))
}

#[cfg(test)]
mod tests {
    use super::{bundle_json, map_json};
    use tera_sql::anonymize::anonymize;

    /// The salt of the tests.
    const SALT: &[u8] = b"the-salt-of-the-tests-of-the-command-line";

    /// The statement of the customer of the tests.
    const SQL: &str = "SELECT customer_email FROM acme_shop.orders WHERE label = 'AcmeCorp'";

    #[test]
    fn the_bundle_holds_no_name_and_no_value_of_the_customer() {
        let bundle = anonymize(&[], SQL, SALT).expect("the statement anonymises");
        let text = bundle_json(&bundle).to_string().to_lowercase();
        for forbidden in ["acme_shop", "orders", "customer_email", "acmecorp"] {
            assert!(
                !text.contains(forbidden),
                "the bundle of the command line still holds {forbidden}: {text}"
            );
        }
    }

    #[test]
    fn the_map_holds_the_names_and_the_values_of_the_customer() {
        let bundle = anonymize(&[], SQL, SALT).expect("the statement anonymises");
        let text = map_json(&bundle).to_string();
        for wanted in ["acme_shop", "orders", "customer_email", "AcmeCorp"] {
            assert!(
                text.contains(wanted),
                "the map of the tokens does not hold {wanted}: {text}"
            );
        }
    }
}
