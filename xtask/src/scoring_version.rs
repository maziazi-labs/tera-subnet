//! `scoring-version-check`: the scoring contract of `Dokumentasi.md` section 12.7, V-7.
//!
//! A `feat`, `fix`, or `perf` pull request that changes a consensus path raises
//! `SCORING_VERSION` by one, updates the golden file of the scoring and the pages of the
//! incentive mechanism. The check reads the title of the pull request and the diff against the
//! base branch.

use std::path::Path;

use serde_json::Value;

use crate::{Failure, git, repo_root};

/// The file that holds the version of the scoring.
const CONSTANTS: &str = "crates/tera-scoring/src/constants.rs";

/// The golden file that carries the version of the scoring.
const GOLDEN: &str = "tests/golden/scoring_golden.json";

/// The pages that describe the incentive mechanism.
const DOCS: &str = "docs/incentive-mechanism/";

/// The types of a pull request that may change the scoring contract (V-7).
const SCORING_TYPES: [&str; 3] = ["feat", "fix", "perf"];

/// The files of the consensus (V-7): the gate rules of section 9.3 with the node count, the
/// canonical and the plan-shape hash of section 9.5, and the evaluator of the validator.
const CONSENSUS_FILES: [&str; 4] = [
    "crates/tera-sql/src/gate.rs",
    "crates/tera-sql/src/guard.rs",
    "crates/tera-sql/src/hash.rs",
    "crates/tera-validator/src/evaluator.rs",
];

/// The directories of the consensus (V-7): the scoring, the specs with the sampling and the lock,
/// and the sandbox with the measurement.
const CONSENSUS_DIRS: [&str; 3] = [
    "crates/tera-scoring/src/",
    "crates/tera-tasks/src/",
    "crates/tera-sandbox/src/",
];

fn usage() {
    eprintln!("usage: cargo xtask scoring-version-check [--base <ref>] [--title <title>]");
    eprintln!("  --base <ref>   the branch the pull request is built on (default: origin/main)");
    eprintln!("  --title <text> the title of the pull request (default: the subject of HEAD)");
}

/// The type of a pull request title: the word before the scope.
///
/// A breaking change writes the type with a `!` (`feat!`), and it changes the scoring contract
/// like every other change of a consensus path.
fn pr_type(title: &str) -> String {
    let head = title.trim();
    let end = head.find(['(', ':']).unwrap_or(head.len());
    head[..end]
        .trim()
        .trim_end_matches('!')
        .to_ascii_lowercase()
}

/// The `SCORING_VERSION` of a `constants.rs` file.
fn scoring_version(text: &str) -> Option<u64> {
    text.lines()
        .map(str::trim)
        .find(|line| line.starts_with("pub const SCORING_VERSION"))
        .and_then(|line| line.split_once('='))
        .map(|(_, value)| value.trim())
        .and_then(|value| {
            value
                .split(|character: char| !character.is_ascii_digit())
                .next()
        })
        .and_then(|digits| digits.parse().ok())
}

/// The `scoring_version` of the golden file.
fn golden_version(text: &str) -> Option<u64> {
    let document: Value = serde_json::from_str(text).ok()?;
    document.get("scoring_version")?.as_u64()
}

/// True when a path belongs to the consensus (V-7).
fn is_consensus(path: &str) -> bool {
    CONSENSUS_FILES.contains(&path) || CONSENSUS_DIRS.iter().any(|dir| path.starts_with(dir))
}

/// The files that changed between `merge_base` and `HEAD`.
fn changed_files(merge_base: &str) -> Result<Vec<String>, Failure> {
    let text = git(&["diff", "--name-only", merge_base])?;
    Ok(text.lines().map(ToString::to_string).collect())
}

/// The scoring version of the file of the working tree.
fn current_version(root: &Path) -> Option<u64> {
    let text = std::fs::read_to_string(root.join(CONSTANTS)).ok()?;
    scoring_version(&text)
}

/// The scoring version of the file at `merge_base`.
fn base_version(merge_base: &str) -> Option<u64> {
    let text = git(&["show", &format!("{merge_base}:{CONSTANTS}")]).ok()?;
    scoring_version(&text)
}

/// `cargo xtask scoring-version-check [--base <ref>] [--title <title>]`.
pub fn run(args: &[String]) -> Result<(), Failure> {
    let mut base = None;
    let mut title = None;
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
            "--title" => {
                title = Some(
                    iter.next()
                        .ok_or_else(|| {
                            Failure::usage("--title needs the title of the pull request")
                        })?
                        .clone(),
                );
            }
            "--help" | "-h" => {
                usage();
                return Ok(());
            }
            other => return Err(Failure::usage(format!("unknown option: {other}"))),
        }
    }
    let base = base.unwrap_or_else(|| "origin/main".to_string());
    let title = match title {
        Some(title) => title,
        None => git(&["log", "-1", "--format=%s"])?,
    };
    let kind = pr_type(&title);
    if !SCORING_TYPES.contains(&kind.as_str()) {
        println!(
            "scoring-version-check: a {kind} pull request does not change the scoring contract"
        );
        return Ok(());
    }
    let Ok(merge_base) = git(&["merge-base", &base, "HEAD"]) else {
        println!("scoring-version-check: {base} does not exist yet, skipped");
        return Ok(());
    };
    let changed = changed_files(&merge_base)?;
    let touched: Vec<&String> = changed.iter().filter(|path| is_consensus(path)).collect();
    if touched.is_empty() {
        println!("scoring-version-check: no consensus path changed, ok");
        return Ok(());
    }
    let root = repo_root();
    let now = current_version(&root);
    let before = base_version(&merge_base);
    let golden = std::fs::read_to_string(root.join(GOLDEN))
        .ok()
        .and_then(|text| golden_version(&text));
    let docs_changed = changed.iter().any(|path| path.starts_with(DOCS));
    let (problems, notes) = contract_problems(before, now, golden, docs_changed);
    for path in &touched {
        println!("scoring-version-check: the consensus path {path} changed");
    }
    if problems.is_empty() {
        for note in &notes {
            println!("scoring-version-check: {note}");
        }
        println!("scoring-version-check: ok");
        return Ok(());
    }
    for note in &notes {
        println!("scoring-version-check: {note}");
    }
    Err(Failure::check(format!(
        "scoring-version-check: the scoring contract of V-7 is not kept:\n  {}",
        problems.join("\n  ")
    )))
}

/// The rules of V-7 for a pull request that changes a consensus path: the problems and the notes.
fn contract_problems(
    before: Option<u64>,
    now: Option<u64>,
    golden: Option<u64>,
    docs_changed: bool,
) -> (Vec<String>, Vec<String>) {
    let mut problems = Vec::new();
    let mut notes = Vec::new();
    match (before, now) {
        (Some(before), Some(now)) if now != before + 1 => problems.push(format!(
            "SCORING_VERSION went from {before} to {now}; a change of a consensus path raises it by one"
        )),
        (None, None) => problems.push("SCORING_VERSION is not readable".to_string()),
        (Some(_), None) => problems.push("SCORING_VERSION is not readable in the code".to_string()),
        (None, Some(_)) => notes.push(
            "the base has no SCORING_VERSION, so the rule of one is not applied".to_string(),
        ),
        _ => {}
    }
    match (golden, now) {
        (None, _) => problems.push(format!("{GOLDEN} carries no scoring version")),
        (Some(golden), Some(now)) if golden != now => problems.push(format!(
            "{GOLDEN} carries the scoring version {golden}, the code carries {now}"
        )),
        _ => {}
    }
    if !docs_changed {
        problems.push(format!("{DOCS} was not updated"));
    }
    (problems, notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_type_of_a_title() {
        assert_eq!(pr_type("feat(scoring): the raw score"), "feat");
        assert_eq!(pr_type("fix: the gate"), "fix");
        assert_eq!(pr_type("perf(sql): the hash"), "perf");
        assert_eq!(pr_type("ci(ops): the pipeline"), "ci");
        assert_eq!(pr_type("docs: the pages"), "docs");
        assert_eq!(pr_type("feat!(scoring): the raw score"), "feat");
        assert_eq!(pr_type("fix!"), "fix");
    }

    #[test]
    fn reads_the_version_of_the_code() {
        let text = "/// The version of the scoring.\npub const SCORING_VERSION: u64 = 2;\n";
        assert_eq!(scoring_version(text), Some(2));
        let text = "pub const SCORING_VERSION: u64 = 11;\npub const OTHER: u64 = 1;\n";
        assert_eq!(scoring_version(text), Some(11));
        assert_eq!(scoring_version("pub const OTHER: u64 = 1;\n"), None);
    }

    #[test]
    fn reads_the_version_of_the_golden_file() {
        let text = "{\n  \"scoring_version\": 2,\n  \"tolerance\": 1e-06\n}";
        assert_eq!(golden_version(text), Some(2));
        assert_eq!(golden_version("{}"), None);
    }

    #[test]
    fn knows_the_consensus_paths() {
        assert!(is_consensus("crates/tera-scoring/src/score.rs"));
        assert!(is_consensus("crates/tera-tasks/src/sampler.rs"));
        assert!(is_consensus("crates/tera-sandbox/src/lib.rs"));
        assert!(is_consensus("crates/tera-sql/src/gate.rs"));
        assert!(is_consensus("crates/tera-sql/src/hash.rs"));
        assert!(is_consensus("crates/tera-validator/src/evaluator.rs"));
        assert!(!is_consensus("crates/tera-scoring/tests/constants.rs"));
        assert!(!is_consensus("crates/tera-sql/src/render.rs"));
        assert!(!is_consensus("docs/incentive-mechanism/scoring.md"));
    }

    #[test]
    fn the_contract_asks_for_the_version_the_golden_file_and_the_pages() {
        let (problems, notes) = contract_problems(Some(2), Some(3), Some(3), true);
        assert!(problems.is_empty(), "{problems:?}");
        assert!(notes.is_empty(), "{notes:?}");
        let (problems, _) = contract_problems(Some(2), Some(2), Some(2), true);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("raises it by one"));
        let (problems, _) = contract_problems(Some(2), Some(3), Some(2), true);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("scoring_golden.json"));
        let (problems, _) = contract_problems(Some(2), Some(3), Some(3), false);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("docs/incentive-mechanism/"));
    }

    #[test]
    fn the_base_without_a_version_is_a_note_and_not_a_problem() {
        let (problems, notes) = contract_problems(None, Some(3), Some(3), true);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(notes.len(), 1, "{notes:?}");
    }

    #[test]
    fn a_version_that_is_gone_is_a_problem() {
        let (problems, _) = contract_problems(Some(2), None, Some(2), true);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("not readable in the code"));
        let (problems, _) = contract_problems(Some(2), Some(3), None, true);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("carries no scoring version"));
    }
}
