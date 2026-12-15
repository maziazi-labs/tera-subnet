//! The `tera-finops` command line: anonymize, deanonymize, lock-task, lint-sql, empirical, version.
//!
//! Specification: Dokumentasi.md section 6.4, section 9, and section 10. Work lane: lane:sql. Built by CM-14, CM-17, CM-23.
//!
//! Every subcommand lives in its own module, so that the empirical module of CM-23 (#23) adds
//! without a conflict.

use std::process::ExitCode;

mod anonymize;
mod deanonymize;
mod empirical;
mod lint_sql;
mod lock_task;
mod options;
mod version;

/// The commands of the command line.
const COMMANDS: [&str; 6] = [
    "anonymize",
    "deanonymize",
    "empirical",
    "lint-sql",
    "lock-task",
    "version",
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first() else {
        print_help();
        return ExitCode::from(2);
    };
    let rest = &args[1..];
    match command.as_str() {
        "anonymize" => anonymize::run(rest),
        "deanonymize" => deanonymize::run(rest),
        "empirical" => empirical::run(rest),
        "lint-sql" => lint_sql::run(rest),
        "lock-task" => lock_task::run(rest),
        "version" => version::run(rest),
        "--help" | "-h" | "help" => {
            print_help();
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("tera-finops: unknown command {other}");
            print_help();
            ExitCode::from(2)
        }
    }
}

/// The help of the command line.
fn print_help() {
    println!(
        "tera-finops: the command line of the anonymizer, the linter, the task locks, and the harness."
    );
    println!();
    println!("Usage:");
    println!(
        "  tera-finops anonymize --query <PATH> [--ddl <PATH>] --out <BUNDLE_JSON> [--mapping-out <TOKEN_MAP_JSON>]"
    );
    println!(
        "  tera-finops deanonymize --bundle <TOKEN_MAP_JSON> (--sql <PATH> | --index-spec <JSON_PATH>)"
    );
    println!("  tera-finops lint-sql <PATH>...");
    println!("  tera-finops lock-task [--dry-run] <TASK_ID>");
    println!(
        "  tera-finops empirical [--tasks <ID,ID>] [--budget-tokens <N>] [--miners <N>] [--model <ID>]"
    );
    println!("  tera-finops version");
    println!();
    println!("Commands:");
    for command in COMMANDS {
        println!("  {command}");
    }
    println!();
    println!("Every command writes its help with --help.");
}
