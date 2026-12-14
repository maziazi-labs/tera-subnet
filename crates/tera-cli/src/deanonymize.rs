//! The `deanonymize` subcommand: the restoration of the names of a customer.
//!
//! Specification: Dokumentasi.md section 6.4. Work lane: lane:sql. Built by CM-17.

use std::process::ExitCode;

use tera_core::wire::IndexSpec;
use tera_sql::anonymize::{deanonymize_index, deanonymize_sql};

use crate::anonymize::read_map;
use crate::options::{self, Options};

/// Run the subcommand.
pub fn run(args: &[String]) -> ExitCode {
    if options::wants_help(args) {
        print_help();
        return ExitCode::SUCCESS;
    }
    let options = Options::parse(args);
    if let Some(unknown) = options.unknown(&["bundle", "sql", "index-spec"]) {
        eprintln!("tera-finops deanonymize: unknown option --{unknown}");
        return ExitCode::from(2);
    }
    let Some(bundle_path) = options.value("bundle") else {
        eprintln!("tera-finops deanonymize: the option --bundle is needed");
        print_help();
        return ExitCode::from(2);
    };
    let sql_path = options.value("sql");
    let spec_path = options.value("index-spec");
    if sql_path.is_none() == spec_path.is_none() {
        eprintln!("tera-finops deanonymize: the option --sql or the option --index-spec is needed");
        print_help();
        return ExitCode::from(2);
    }
    let mapping = match read_map(bundle_path) {
        Ok(mapping) => mapping,
        Err(error) => {
            eprintln!("tera-finops deanonymize: {error}");
            return ExitCode::from(1);
        }
    };
    if let Some(path) = sql_path {
        let sql = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("tera-finops deanonymize: the file {path} is not readable: {error}");
                return ExitCode::from(1);
            }
        };
        match deanonymize_sql(&sql, &mapping) {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("tera-finops deanonymize: {}: {error}", error.code());
                ExitCode::from(1)
            }
        }
    } else if let Some(path) = spec_path {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("tera-finops deanonymize: the file {path} is not readable: {error}");
                return ExitCode::from(1);
            }
        };
        let spec: IndexSpec = match serde_json::from_str(&text) {
            Ok(spec) => spec,
            Err(error) => {
                eprintln!(
                    "tera-finops deanonymize: the file {path} does not hold an index: {error}"
                );
                return ExitCode::from(1);
            }
        };
        match deanonymize_index(&spec, &mapping) {
            Ok(ddl) => {
                println!("{ddl}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("tera-finops deanonymize: {}: {error}", error.code());
                ExitCode::from(1)
            }
        }
    } else {
        ExitCode::from(2)
    }
}

/// The help of the subcommand.
fn print_help() {
    println!("tera-finops deanonymize: the restoration of the names of a customer.");
    println!();
    println!("Usage:");
    println!(
        "  tera-finops deanonymize --bundle <TOKEN_MAP_JSON> (--sql <PATH> | --index-spec <JSON_PATH>)"
    );
    println!();
    println!("Options:");
    println!("  --bundle <TOKEN_MAP_JSON>  the file of the map of the tokens");
    println!("  --sql <PATH>                the statement to restore");
    println!(
        "  --index-spec <JSON_PATH>    the index to restore; the DDL is written with CONCURRENTLY"
    );
    println!();
    println!("The restored statement goes to the standard output.");
}
