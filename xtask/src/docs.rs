//! `sync-docs` and `docs-guard`: the documentation checks of `Dokumentasi.md` section 12.
//!
//! Specification: Dokumentasi.md section 12.7, invariants V-10. Work lane: `lane:ops`.
//! Built by CM-24.
//!
//! `sync-docs` writes the generated reference pages of `docs/reference/` and checks the
//! committed ones with `--check`. `docs-guard` enforces V-10: a change of a path whose
//! documentation must travel with it needs a change of `docs/` in the same pull request.

use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::{Failure, git, repo_root};

/// The generated page of the command line.
const CLI_PAGE: &str = "docs/reference/cli.md";

/// The schemas that the reference pages carry.
const SCHEMAS: [&str; 3] = [
    "docs/reference/wire.schema.json",
    "docs/reference/sidecar-protocol.schema.json",
    "docs/reference/results.schema.json",
];

/// The files whose change needs a change of the documentation (V-10).
const DOC_TRIGGER_FILES: [&str; 1] = ["crates/tera-core/src/wire.rs"];

/// The directories whose change needs a change of the documentation (V-10).
const DOC_TRIGGER_DIRS: [&str; 2] = ["crates/tera-cli/src/", "crates/tera-scoring/src/"];

/// The directory that held the duplicate of the documentation of the repository.
const DUPLICATE_DOCS: &str = "web/src/content/docs";

/// The documentation of the repository; a change of it satisfies V-10.
const DOCS_PREFIX: &str = "docs/";

/// `cargo xtask sync-docs [--check]`.
pub fn sync_docs(args: &[String]) -> Result<(), Failure> {
    let mut check = false;
    for arg in args {
        match arg.as_str() {
            "--check" => check = true,
            other => return Err(Failure::usage(format!("unknown option: {other}"))),
        }
    }
    let root = repo_root();
    check_schemas(&root)?;
    let page = cli_page(&root)?;
    let path = root.join(CLI_PAGE);
    if check {
        match std::fs::read_to_string(&path) {
            Ok(current) if current == page => {}
            Ok(_) => {
                return Err(Failure::check(format!(
                    "{CLI_PAGE} is out of date; run `cargo xtask sync-docs` and commit the result"
                )));
            }
            Err(error) => {
                return Err(Failure::check(format!(
                    "{CLI_PAGE} is missing ({error}); run `cargo xtask sync-docs`"
                )));
            }
        }
        println!("sync-docs: the generated reference pages are up to date");
        return Ok(());
    }
    write_page(&path, &page)?;
    println!("sync-docs: wrote {CLI_PAGE}");
    Ok(())
}

/// `cargo xtask docs-guard [--base <ref>] [--docs-not-needed]`.
pub fn docs_guard(args: &[String]) -> Result<(), Failure> {
    let mut base = None;
    let mut waived = false;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--base" => {
                base = Some(
                    iter.next()
                        .ok_or_else(|| Failure::usage("--base needs a git ref"))?
                        .clone(),
                );
            }
            "--docs-not-needed" => waived = true,
            other => return Err(Failure::usage(format!("unknown option: {other}"))),
        }
    }
    let base = base.unwrap_or_else(|| "origin/main".to_string());
    let root = repo_root();
    let mut problems = Vec::new();
    let duplicate = duplicate_docs(&root);
    if !duplicate.is_empty() {
        problems.push(format!(
            "{DUPLICATE_DOCS} holds {}; the documentation lives in {DOCS_PREFIX} only",
            duplicate.join(", ")
        ));
    }
    let Ok(merge_base) = git(&["merge-base", &base, "HEAD"]) else {
        // The base ref is missing: the diff of the pull request cannot be read, but the
        // problems that need no diff (a duplicate of the documentation) still count.
        println!("docs-guard: {base} does not exist yet, the diff is skipped");
        if problems.is_empty() {
            println!("docs-guard: ok");
            return Ok(());
        }
        return Err(Failure::check(format!(
            "docs-guard: the documentation does not travel with the code:\n  {}\nthe label docs-not-needed waives the first rule",
            problems.join("\n  ")
        )));
    };
    let changed = git(&["diff", "--name-only", &merge_base])?;
    let changed: Vec<String> = changed.lines().map(ToString::to_string).collect();
    let triggers: Vec<&String> = changed.iter().filter(|path| needs_docs(path)).collect();
    if triggers.is_empty() {
        println!("docs-guard: no path whose documentation travels with it changed, ok");
    } else if changed.iter().any(|path| path.starts_with(DOCS_PREFIX)) {
        for path in &triggers {
            println!("docs-guard: {path} changed and {DOCS_PREFIX} changed with it");
        }
    } else if waived {
        println!(
            "docs-guard: {} changed and {DOCS_PREFIX} did not; waived by the label docs-not-needed",
            triggers
                .iter()
                .map(|path| path.as_str())
                .collect::<Vec<&str>>()
                .join(", ")
        );
    } else {
        for path in &triggers {
            problems.push(format!(
                "{path} changed without a change of {DOCS_PREFIX} (V-10)"
            ));
        }
    }
    if problems.is_empty() {
        println!("docs-guard: ok");
        return Ok(());
    }
    Err(Failure::check(format!(
        "docs-guard: the documentation does not travel with the code:\n  {}\nthe label docs-not-needed waives the first rule",
        problems.join("\n  ")
    )))
}

/// True when a change of the path needs a change of the documentation (V-10).
fn needs_docs(path: &str) -> bool {
    DOC_TRIGGER_FILES.contains(&path) || DOC_TRIGGER_DIRS.iter().any(|dir| path.starts_with(dir))
}

/// The markdown files of the duplicate of the documentation, if the duplicate is there.
fn duplicate_docs(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack = vec![root.join(DUPLICATE_DOCS)];
    while let Some(directory) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == "md") {
                found.push(
                    path.strip_prefix(root)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
    }
    found.sort();
    found
}

/// The schemas of the reference pages must be there and must parse.
fn check_schemas(root: &Path) -> Result<(), Failure> {
    let mut problems = Vec::new();
    for relative in SCHEMAS {
        let path = root.join(relative);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                problems.push(format!("{relative} is missing ({error})"));
                continue;
            }
        };
        match serde_json::from_str::<Value>(&text) {
            Ok(document) if document.get("$schema").is_some() => {}
            Ok(_) => problems.push(format!("{relative} carries no $schema key")),
            Err(error) => problems.push(format!("{relative} is not valid JSON: {error}")),
        }
    }
    if problems.is_empty() {
        println!("sync-docs: the reference schemas are there and parse");
        return Ok(());
    }
    Err(Failure::check(format!(
        "sync-docs: the reference schemas are not in order:\n  {}",
        problems.join("\n  ")
    )))
}

/// The help of the command line, as the page of the reference shows it.
fn cli_page(root: &Path) -> Result<String, Failure> {
    let output = Command::new("cargo")
        .args([
            "run",
            "--quiet",
            "-p",
            "tera-cli",
            "--bin",
            "tera-finops",
            "--",
            "--help",
        ])
        .current_dir(root)
        .output()
        .map_err(|e| Failure::check(format!("sync-docs: cannot run the command line: {e}")))?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        return Err(Failure::check(format!(
            "sync-docs: the command line failed: {}",
            error.trim()
        )));
    }
    let help = String::from_utf8_lossy(&output.stdout).into_owned();
    Ok(format!(
        "---\ntitle: The tera-finops command line reference\ndescription: \"The commands of the tera-finops command line and the flags of every command.\"\n---\n\n<!-- Generated by `cargo xtask sync-docs` from the help of `tera-finops`. Do not edit this page by hand. -->\n\n```text\n{help}```\n"
    ))
}

/// Write a generated page, so that the file ends with a newline.
fn write_page(path: &Path, text: &str) -> Result<(), Failure> {
    std::fs::write(path, text)
        .map_err(|e| Failure::check(format!("sync-docs: cannot write {}: {e}", path.display())))
}
