//! The `version` subcommand: the version of the command line.
//!
//! Specification: Dokumentasi.md section 6.4. Work lane: lane:sql. Built by CM-17.

use std::process::ExitCode;

use crate::options::{self, Options};

/// Run the subcommand.
pub fn run(args: &[String]) -> ExitCode {
    if options::wants_help(args) {
        print_help();
        return ExitCode::SUCCESS;
    }
    let options = Options::parse(args);
    if let Some(unknown) = options.unknown(&[]) {
        eprintln!("tera-finops version: unknown option --{unknown}");
        return ExitCode::from(2);
    }
    println!("tera-finops {}", env!("CARGO_PKG_VERSION"));
    ExitCode::SUCCESS
}

/// The help of the subcommand.
fn print_help() {
    println!("tera-finops version: the version of the command line.");
    println!();
    println!("Usage:");
    println!("  tera-finops version");
}
