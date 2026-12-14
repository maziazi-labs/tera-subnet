//! `protect-tests`: the protected set of `Dokumentasi.md` section 12.1 and the checks M1 and M2 of
//! section 12.2.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::io::IsTerminal;
use std::path::Path;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::{Failure, git, repo_root};

/// Path of the manifest; it is outside its own hash list.
const MANIFEST: &str = "tests/protected.manifest";

/// Whole files whose bytes are hashed.
const PROTECTED_FILES: [&str; 12] = [
    ".github/CODEOWNERS",
    ".github/workflows/pipeline.yml",
    ".sqlfluff",
    "CONTRIBUTING.md",
    "Makefile",
    "clippy.toml",
    "deny.toml",
    "release-gates.toml",
    "release-please-config.json",
    "rust-toolchain.toml",
    "rustfmt.toml",
    "xtask/src/protect.rs",
];

/// Directories whose files are hashed one by one.
const PROTECTED_DIRS: [&str; 2] = ["crates/tera-spec-tests", "tests/golden"];

/// Tables of a TOML file, hashed as their raw section text.
const PROTECTED_TABLES: [(&str, &str); 2] = [
    ("sidecar/pyproject.toml", "tool.ruff"),
    ("sidecar/pyproject.toml", "tool.radon"),
];

/// Attributes that weaken a spec test (M2).
const FORBIDDEN_ATTRIBUTES: [&str; 4] = ["#[ignore", "#[should_panic", "#[allow(", "#[cfg("];

/// Lowercase hex SHA-256 of `bytes`.
fn hex_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in &digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn read(root: &Path, relative: &str) -> Option<Vec<u8>> {
    fs::read(root.join(relative)).ok()
}

/// Every file under `dir`, relative to `root`, sorted.
fn files_under(root: &Path, dir: &str) -> Vec<String> {
    let mut out = Vec::new();
    walk(root, &root.join(dir), &mut out);
    out.sort();
    out
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(root, &path, out);
        } else if let Ok(relative) = path.strip_prefix(root) {
            out.push(relative.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// The text of `[table]` up to the next table header.
fn table_section(text: &str, table: &str) -> Option<String> {
    let header = format!("[{table}]");
    let start = text.find(&header)?;
    let rest = &text[start..];
    let end = rest[header.len()..]
        .find("\n[")
        .map_or(rest.len(), |i| header.len() + i);
    Some(rest[..end].to_string())
}

/// Hashes of the protected set as it is on disk.
fn current(root: &Path) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let mut files = BTreeMap::new();
    let mut tables = BTreeMap::new();
    for file in PROTECTED_FILES {
        if let Some(bytes) = read(root, file) {
            files.insert(file.to_string(), hex_sha256(&bytes));
        }
    }
    for dir in PROTECTED_DIRS {
        for file in files_under(root, dir) {
            if let Some(bytes) = read(root, &file) {
                files.insert(file.clone(), hex_sha256(&bytes));
            }
        }
    }
    for (file, table) in PROTECTED_TABLES {
        if let Some(bytes) = read(root, file) {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            if let Some(section) = table_section(&text, table) {
                tables.insert(format!("{file}#{table}"), hex_sha256(section.as_bytes()));
            }
        }
    }
    (files, tables)
}

/// The names of the `spec_test!(name, { ... })` invocations of a file.
///
/// The macro expands to a `#[test]` function, but the call site carries the name of the test,
/// not a `#[test]` attribute, so the scan of the attributes does not find it.
fn spec_test_names(text: &str) -> Vec<String> {
    const CALL: &str = "spec_test!(";
    let mut names = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(CALL) {
        let after = &rest[start + CALL.len()..];
        let name: String = after
            .trim_start()
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() {
            names.push(name);
        }
        rest = after;
    }
    names
}

/// The `#[test]` functions of the spec-test crate, as `<file>::<name>`.
fn test_ids(root: &Path) -> Vec<String> {
    let mut ids = Vec::new();
    for file in files_under(root, "crates/tera-spec-tests") {
        if !Path::new(&file)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"))
        {
            continue;
        }
        let Some(bytes) = read(root, &file) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let mut marked = false;
        for line in text.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("#[test]") || trimmed.starts_with("#[tokio::test") {
                marked = true;
            } else if marked {
                if let Some(name) = trimmed
                    .strip_prefix("fn ")
                    .and_then(|rest| rest.split('(').next())
                {
                    // A metavariable is the body of the macro, not a test of its own.
                    if !name.starts_with('$') {
                        ids.push(format!("{file}::{name}"));
                    }
                }
                marked = false;
            }
        }
        for name in spec_test_names(&text) {
            ids.push(format!("{file}::{name}"));
        }
    }
    ids.sort();
    ids.dedup();
    ids
}

/// The `key` object of a manifest as a map of strings.
fn string_map(manifest: &Value, key: &str) -> BTreeMap<String, String> {
    manifest
        .get(key)
        .and_then(Value::as_object)
        .map(|object| {
            object
                .iter()
                .filter_map(|(name, value)| {
                    value.as_str().map(|text| (name.clone(), text.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn string_list(manifest: &Value, key: &str) -> Vec<String> {
    manifest
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn diff_maps(
    kind: &str,
    expected: &BTreeMap<String, String>,
    actual: &BTreeMap<String, String>,
    problems: &mut Vec<String>,
) {
    for (path, hash) in expected {
        match actual.get(path) {
            None => problems.push(format!("{kind}: {path} is missing")),
            Some(now) if now != hash => problems.push(format!("{kind}: {path} changed")),
            Some(_) => {}
        }
    }
    for path in actual.keys() {
        if !expected.contains_key(path) {
            problems.push(format!(
                "{kind}: {path} is new; the owner runs `cargo xtask protect-tests --update`"
            ));
        }
    }
}

/// The problem to report when the protected set differs from `base`, if it does.
fn base_diff(
    base: &str,
    files: &BTreeMap<String, String>,
    tables: &BTreeMap<String, String>,
) -> Option<String> {
    let text = git(&["show", &format!("{base}:{MANIFEST}")]).ok()?;
    let other = serde_json::from_str::<Value>(&text).ok()?;
    let changed = string_map(&other, "files")
        .iter()
        .any(|(path, hash)| files.get(path) != Some(hash))
        || string_map(&other, "toml_tables")
            .iter()
            .any(|(path, hash)| tables.get(path) != Some(hash));
    changed.then(|| format!("the protected set differs from {base}"))
}

/// One JSON string.
fn json_string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
}

/// The manifest as text.
///
/// Every value stands on its own line: the secret scan reads a path next to a 64 hex value as
/// a secret, and the manifest holds hashes, not secrets.
fn render_manifest(document: &Map<String, Value>) -> String {
    let mut out = String::from("{\n");
    let mut keys: Vec<&String> = document.keys().collect();
    keys.sort();
    for (index, key) in keys.iter().enumerate() {
        let last = index + 1 == keys.len();
        let name = json_string(key);
        match document.get(*key) {
            Some(Value::Object(map)) => {
                let _ = writeln!(out, "  {name}: {{");
                let mut entries: Vec<(&String, &Value)> = map.iter().collect();
                entries.sort_by(|left, right| left.0.cmp(right.0));
                for (position, (entry, value)) in entries.iter().enumerate() {
                    let comma = if position + 1 == entries.len() {
                        ""
                    } else {
                        ","
                    };
                    let hash = json_string(value.as_str().unwrap_or_default());
                    let _ = writeln!(out, "    {}:\n      {hash}{comma}", json_string(entry));
                }
                out.push_str(if last { "  }\n" } else { "  },\n" });
            }
            Some(Value::Array(items)) => {
                let _ = writeln!(out, "  {name}: [");
                for (position, item) in items.iter().enumerate() {
                    let comma = if position + 1 == items.len() { "" } else { "," };
                    let text = json_string(item.as_str().unwrap_or_default());
                    let _ = writeln!(out, "    {text}{comma}");
                }
                out.push_str(if last { "  ]\n" } else { "  ],\n" });
            }
            Some(other) => {
                let text = serde_json::to_string(other).unwrap_or_else(|_| "null".to_string());
                if last {
                    let _ = writeln!(out, "  {name}: {text}");
                } else {
                    let _ = writeln!(out, "  {name}:\n    {text},");
                }
            }
            None => {}
        }
    }
    out.push_str("}\n");
    out
}

/// The `Protected-Change:` trailer in the commits between the base and the head.
fn trailer_present(base: Option<&str>) -> bool {
    let Some(base) = base else {
        return false;
    };
    let Ok(text) = git(&["log", "--format=%B", &format!("{base}..HEAD")]) else {
        return false;
    };
    text.lines()
        .any(|line| line.starts_with("Protected-Change:"))
}

fn load(root: &Path) -> Option<Value> {
    serde_json::from_slice(&read(root, MANIFEST)?).ok()
}

fn report(problems: &[String], notes: &[String]) -> Result<(), Failure> {
    for note in notes {
        println!("protect-tests: {note}");
    }
    if problems.is_empty() {
        println!("protect-tests: ok");
        return Ok(());
    }
    Err(Failure::check(format!(
        "protect-tests:\n  {}",
        problems.join("\n  ")
    )))
}

/// M1: the protected set matches the manifest, and with `--base` also the base branch.
fn check_set(root: &Path, base: Option<&str>, approved: bool) -> Result<(), Failure> {
    let Some(manifest) = load(root) else {
        println!("protect-tests: no {MANIFEST} yet; CM-08 records the scaffold commit");
        return Ok(());
    };
    let (files, tables) = current(root);
    let mut problems = Vec::new();
    let mut notes = Vec::new();
    // The change of the protected set needs the label of the owner or the trailer of the
    // commit (section 12.2, M5).
    let mut diffs = Vec::new();
    diff_maps("file", &string_map(&manifest, "files"), &files, &mut diffs);
    diff_maps(
        "table",
        &string_map(&manifest, "toml_tables"),
        &tables,
        &mut diffs,
    );
    if let Some(base) = base
        && let Some(problem) = base_diff(base, &files, &tables)
    {
        diffs.push(problem);
    }
    // A missing test never needs an approval: that is a weakened test, not a changed file.
    let expected_ids = string_list(&manifest, "test_ids");
    let ids = test_ids(root);
    for id in &expected_ids {
        if !ids.contains(id) {
            problems.push(format!("test id {id} is missing"));
        }
    }
    if ids.len() < expected_ids.len() {
        problems.push(format!(
            "{} spec tests now, {} in the manifest",
            ids.len(),
            expected_ids.len()
        ));
    }
    if !diffs.is_empty() {
        if approved || trailer_present(base) {
            notes.extend(diffs.iter().map(|diff| format!("approved: {diff}")));
        } else {
            problems.extend(diffs);
            problems.push(
                "the pull request needs the label tests-change-approved or the trailer Protected-Change: <reason>"
                    .to_string(),
            );
        }
    }
    report(&problems, &notes)
}

/// Entries of `tests/pending.toml`: non-comment lines with an assignment.
fn pending_entries(text: &str) -> usize {
    text.lines()
        .filter(|line| {
            let trimmed = line.trim();
            !trimmed.is_empty() && !trimmed.starts_with('#') && trimmed.contains('=')
        })
        .count()
}

fn tolerance(text: &str) -> Option<String> {
    text.lines()
        .find(|line| line.trim_start().starts_with("\"tolerance\""))
        .and_then(|line| line.split_once(':'))
        .map(|(_, value)| value.trim().trim_end_matches(',').to_string())
}

/// M2: nothing weakens a spec test, and `tests/pending.toml` did not grow after the scaffold commit.
fn lint_set(root: &Path) -> Result<(), Failure> {
    let mut problems = Vec::new();
    for file in files_under(root, "crates/tera-spec-tests") {
        if !Path::new(&file)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"))
        {
            continue;
        }
        let Some(bytes) = read(root, &file) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        for (number, line) in text.lines().enumerate() {
            let trimmed = line.trim_start();
            if FORBIDDEN_ATTRIBUTES
                .iter()
                .any(|attribute| trimmed.starts_with(attribute))
            {
                problems.push(format!("{file}:{}: {trimmed}", number + 1));
            }
        }
    }
    let mut notes = Vec::new();
    if let Some(manifest) = load(root)
        && let Some(scaffold) = manifest.get("scaffold_commit").and_then(Value::as_str)
    {
        let now = read(root, "tests/pending.toml")
            .map_or(0, |bytes| pending_entries(&String::from_utf8_lossy(&bytes)));
        // The scaffold commit has to stay in the history of the base branch, otherwise the
        // pending table of that moment cannot be read any more.
        match git(&["show", &format!("{scaffold}:tests/pending.toml")]) {
            Ok(text) => {
                let before = pending_entries(&text);
                if now > before {
                    problems.push(format!(
                        "tests/pending.toml grew from {before} to {now} entries after the scaffold commit"
                    ));
                }
            }
            Err(_) => notes.push(format!(
                "the scaffold commit {scaffold} is not readable; the owner re-records the manifest"
            )),
        }
        let now_tolerance = read(root, "tests/golden/scoring_golden.json")
            .and_then(|bytes| tolerance(&String::from_utf8_lossy(&bytes)));
        let before_tolerance = git(&[
            "show",
            &format!("{scaffold}:tests/golden/scoring_golden.json"),
        ])
        .ok()
        .and_then(|text| tolerance(&text));
        if let (Some(now), Some(before)) = (now_tolerance, before_tolerance)
            && now != before
        {
            problems.push(format!(
                "the golden tolerance changed from {before} to {now}"
            ));
        }
    }
    report(&problems, &notes)
}

/// Rewrite the manifest. Only a human on a terminal may do this (section 12.2).
fn update_manifest(root: &Path, record_scaffold: bool, base: Option<&str>) -> Result<(), Failure> {
    if std::env::var("PGFIN_HUMAN_UPDATE").as_deref() != Ok("1") || !std::io::stdout().is_terminal()
    {
        return Err(Failure::check(
            "protect-tests --update needs a human on a terminal with PGFIN_HUMAN_UPDATE=1",
        ));
    }
    let (files, tables) = current(root);
    let scaffold = if record_scaffold {
        // The commit the change is based on: it stays in the history of the base branch, so the
        // lint can still read the pending table of that moment after the squash merge.
        let commit = match base {
            Some(base) => match git(&["merge-base", "HEAD", base]) {
                Ok(commit) => commit,
                Err(_) => git(&["rev-parse", "HEAD"])?,
            },
            None => git(&["rev-parse", "HEAD"])?,
        };
        Value::String(commit)
    } else {
        load(root)
            .and_then(|manifest| manifest.get("scaffold_commit").cloned())
            .unwrap_or(Value::Null)
    };
    let mut manifest = Map::new();
    manifest.insert("version".to_string(), json!(1));
    manifest.insert("scaffold_commit".to_string(), scaffold);
    manifest.insert("files".to_string(), json!(files));
    manifest.insert("toml_tables".to_string(), json!(tables));
    manifest.insert("test_ids".to_string(), json!(test_ids(root)));
    let text = render_manifest(&manifest);
    serde_json::from_str::<Value>(&text).map_err(|error| {
        Failure::check(format!(
            "protect-tests: the manifest is not valid JSON: {error}"
        ))
    })?;
    fs::write(root.join(MANIFEST), &text).map_err(|error| {
        Failure::check(format!("protect-tests: cannot write {MANIFEST}: {error}"))
    })?;
    println!("protect-tests: {MANIFEST} written");
    Ok(())
}

/// `cargo xtask protect-tests [--check] [--lint] [--update [--record-scaffold]] [--base <ref>]`.
pub fn run(args: &[String]) -> Result<(), Failure> {
    let (mut check, mut lint, mut update, mut record) = (false, false, false, false);
    let mut approved = false;
    let mut base = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--check" => check = true,
            "--lint" => lint = true,
            "--update" => update = true,
            "--record-scaffold" => record = true,
            "--approved" => approved = true,
            "--base" => {
                base = Some(
                    iter.next()
                        .ok_or_else(|| Failure::usage("--base needs a git ref"))?
                        .clone(),
                );
            }
            other => return Err(Failure::usage(format!("unknown option: {other}"))),
        }
    }
    if !check && !lint && !update {
        check = true;
    }
    let root = repo_root();
    if update {
        return update_manifest(&root, record, base.as_deref());
    }
    if check {
        check_set(&root, base.as_deref(), approved)?;
    }
    if lint {
        lint_set(&root)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_the_empty_input() {
        assert_eq!(
            hex_sha256(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn reads_one_table_only() {
        let text =
            "[project]\nname = \"x\"\n\n[tool.ruff]\nline-length = 100\n\n[tool.radon]\ncc = 10\n";
        let section = table_section(text, "tool.ruff").expect("section");
        assert!(section.starts_with("[tool.ruff]"));
        assert!(section.contains("line-length = 100"));
        assert!(!section.contains("tool.radon"));
        assert!(table_section(text, "tool.mypy").is_none());
    }

    #[test]
    fn reports_changed_missing_and_new() {
        let expected: BTreeMap<String, String> = [
            ("a".to_string(), "1".to_string()),
            ("b".to_string(), "2".to_string()),
        ]
        .into_iter()
        .collect();
        let actual: BTreeMap<String, String> = [
            ("a".to_string(), "9".to_string()),
            ("c".to_string(), "3".to_string()),
        ]
        .into_iter()
        .collect();
        let mut problems = Vec::new();
        diff_maps("file", &expected, &actual, &mut problems);
        assert_eq!(problems.len(), 3);
        assert!(problems.iter().any(|problem| problem.contains("a changed")));
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("b is missing"))
        );
        assert!(problems.iter().any(|problem| problem.contains("c is new")));
    }

    #[test]
    fn counts_only_pending_entries() {
        let text = "# comment\n\n\"a::b\" = \"T-1\"\n\"c::d\" = \"T-2\"\n";
        assert_eq!(pending_entries(text), 2);
    }

    #[test]
    fn reads_the_golden_tolerance() {
        let text = "{\n  \"tolerance\": 1e-06,\n  \"cases\": []\n}";
        assert_eq!(tolerance(text).as_deref(), Some("1e-06"));
        assert!(tolerance("{}").is_none());
    }

    #[test]
    fn the_manifest_puts_every_value_on_its_own_line() {
        let mut document = Map::new();
        document.insert("version".to_string(), json!(1));
        let mut files = Map::new();
        files.insert(
            "tests/golden/btauth_vectors.json".to_string(),
            json!("a".repeat(64)),
        );
        document.insert("files".to_string(), Value::Object(files));
        let text = render_manifest(&document);
        assert!(
            text.contains("\"tests/golden/btauth_vectors.json\":\n      \""),
            "the hash stands on the next line: {text}"
        );
        let parsed: Value = serde_json::from_str(&text).expect("the manifest is JSON");
        assert_eq!(parsed["version"], json!(1));
    }

    #[test]
    fn the_manifest_ends_without_a_comma() {
        let mut document = Map::new();
        document.insert("version".to_string(), json!(1));
        document.insert("scaffold_commit".to_string(), json!("abc"));
        let text = render_manifest(&document);
        assert!(text.ends_with("  \"version\": 1\n}\n"), "{text}");
        assert!(serde_json::from_str::<Value>(&text).is_ok());
    }

    #[test]
    fn finds_marked_test_functions_only() {
        let root = std::env::temp_dir().join(format!("protect-ids-{}", std::process::id()));
        let dir = root.join("crates/tera-spec-tests/tests");
        fs::create_dir_all(&dir).expect("create dir");
        fs::write(
            dir.join("a.rs"),
            "#[test]\nfn s1_x() {}\n\nfn helper() {}\n",
        )
        .expect("write");
        let ids = test_ids(&root);
        assert_eq!(
            ids,
            vec!["crates/tera-spec-tests/tests/a.rs::s1_x".to_string()]
        );
        fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn finds_the_spec_test_invocations() {
        let root = std::env::temp_dir().join(format!("protect-spec-{}", std::process::id()));
        let dir = root.join("crates/tera-spec-tests/tests");
        fs::create_dir_all(&dir).expect("create dir");
        fs::write(
            dir.join("a.rs"),
            "spec_test!(s1_one, {\n    assert!(true);\n});\n\nspec_test!(s1_two, {});\n",
        )
        .expect("write");
        let ids = test_ids(&root);
        assert_eq!(
            ids,
            vec![
                "crates/tera-spec-tests/tests/a.rs::s1_one".to_string(),
                "crates/tera-spec-tests/tests/a.rs::s1_two".to_string(),
            ]
        );
        fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn the_metavariable_of_the_macro_is_no_test() {
        let root = std::env::temp_dir().join(format!("protect-meta-{}", std::process::id()));
        let dir = root.join("crates/tera-spec-tests/src");
        fs::create_dir_all(&dir).expect("create dir");
        fs::write(
            dir.join("lib.rs"),
            "macro_rules! spec_test {\n    ($name:ident, $body:block) => {\n        #[test]\n        fn $name() {}\n    };\n}\n",
        )
        .expect("write");
        let ids = test_ids(&root);
        assert!(ids.is_empty(), "{ids:?}");
        fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn every_invocation_of_the_spec_test_crate_is_an_id() {
        let root = crate::repo_root();
        let ids = test_ids(&root);
        assert!(
            ids.iter().all(|id| !id.contains('$')),
            "a metavariable is not a test: {ids:?}"
        );
        let calls: usize = files_under(&root, "crates/tera-spec-tests")
            .iter()
            .filter(|file| {
                Path::new(file)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"))
            })
            .map(|file| {
                read(&root, file).map_or(0, |bytes| {
                    String::from_utf8_lossy(&bytes)
                        .matches("spec_test!(")
                        .count()
                })
            })
            .sum();
        assert!(calls > 0, "the spec-test crate holds invocations");
        assert!(
            ids.len() >= calls,
            "every invocation is an id: {} ids, {calls} invocations",
            ids.len()
        );
    }
}
