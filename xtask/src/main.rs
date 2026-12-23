//! Repository automation: `cargo xtask <command>`.
//!
//! Specification: Dokumentasi.md section 12. Work lane: `lane:ops`. Built by CM-02.

mod docs;
mod gates;
mod language;
mod measure;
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

fn usage() {
    eprintln!("usage: cargo xtask <command> [options]");
    eprintln!("  no-manual-version --base <ref> [--allow-release-bot]");
    eprintln!("  language-boundary");
    eprintln!("  release-check <version> [--dry-run] [--file <path>]");
    eprintln!("  protect-tests [--check] [--lint] [--update [--record-scaffold]] [--base <ref>]");
    eprintln!("  gen-schema [--check]");
    eprintln!("  scoring-version-check [--base <ref>] [--title <title>]");
    eprintln!("  sync-docs [--check]");
    eprintln!("  docs-guard [--base <ref>] [--docs-not-needed]");
    measure::usage();
}

/// `git` for the repository of the current directory. In a linked worktree git exports `GIT_DIR` to
/// hooks without `GIT_WORK_TREE`, which makes the current directory the root of the working tree.
fn git_command() -> Command {
    let mut command = Command::new("git");
    command.env_remove("GIT_DIR");
    command
}

/// Root of the git working tree, or the current directory outside git.
#[must_use]
pub fn repo_root() -> PathBuf {
    let from_git = git_command()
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
    let out = git_command()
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
        "sync-docs" => docs::sync_docs(rest),
        "docs-guard" => docs::docs_guard(rest),
        "measure-anchors" => measure::run(rest),
        "help" | "--help" | "-h" => {
            usage();
            Ok(())
        }
        other => Err(Failure::usage(format!("unknown command: {other}"))),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("{}", failure.message);
            ExitCode::from(failure.code)
        }
    }
}
