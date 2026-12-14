//! Repository automation: `cargo xtask <command>`.
//!
//! Specification: Dokumentasi.md section 12. Work lane: `lane:ops`. Built by CM-02.

mod gates;
mod language;
mod protect;
mod schema;
mod scoring_version;
mod version;

use std::path::PathBuf;
use std::process::{Command, ExitCode};

/// A failed check: a message for the user and the process exit code.
pub struct Failure {
    pub message: String,
    pub code: u8,
}

impl Failure {
    /// The check ran and the repository does not satisfy it.
    pub fn check(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: 1,
        }
    }

    /// The command line was wrong.
    pub fn usage(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code: 2,
        }
    }
}

/// Stubs for checks that later commits implement.
const STUBS: [(&str, &str); 2] = [("sync-docs", "CM-24"), ("docs-guard", "CM-24")];

fn usage() {
    eprintln!("usage: cargo xtask <command> [options]");
    eprintln!("  no-manual-version --base <ref> [--allow-release-bot]");
    eprintln!("  language-boundary");
    eprintln!("  release-check <version> [--dry-run] [--file <path>]");
    eprintln!("  protect-tests [--check] [--lint] [--update [--record-scaffold]] [--base <ref>]");
    eprintln!("  gen-schema [--check]");
    eprintln!("  scoring-version-check [--base <ref>] [--title <title>]");
    for (name, cm) in STUBS {
        eprintln!("  {name} [--allow-stub]   (stub until {cm})");
    }
}

/// Root of the git working tree, or the current directory outside git.
#[must_use]
pub fn repo_root() -> PathBuf {
    let from_git = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok();
    if let Some(out) = from_git.filter(|o| o.status.success()) {
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !text.is_empty() {
            return PathBuf::from(text);
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Run `git` with the given arguments and return trimmed standard output.
pub fn git(args: &[&str]) -> Result<String, Failure> {
    let out = Command::new("git")
        .args(args)
        .output()
        .map_err(|e| Failure::check(format!("cannot run git: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(Failure::check(format!(
            "git {} failed: {}",
            args.join(" "),
            err.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn stub(name: &str, cm: &str, args: &[String]) -> Result<(), Failure> {
    if args.iter().any(|a| a == "--allow-stub") {
        println!("{name}: stub, implemented by {cm}; allowed by --allow-stub");
        return Ok(());
    }
    Err(Failure {
        message: format!("{name}: not implemented yet, built by {cm}"),
        code: 3,
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((command, rest)) = args.split_first() else {
        usage();
        return ExitCode::from(2);
    };
    let result = match command.as_str() {
        "no-manual-version" => version::run(rest),
        "protect-tests" => protect::run(rest),
        "language-boundary" => language::run(),
        "release-check" => gates::run(rest),
        "gen-schema" => schema::run(rest),
        "scoring-version-check" => scoring_version::run(rest),
        "help" | "--help" | "-h" => {
            usage();
            Ok(())
        }
        other => match STUBS.iter().find(|(name, _)| *name == other) {
            Some((name, cm)) => stub(name, cm, rest),
            None => Err(Failure::usage(format!("unknown command: {other}"))),
        },
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("{}", failure.message);
            ExitCode::from(failure.code)
        }
    }
}
