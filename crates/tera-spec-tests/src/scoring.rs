//! The helpers of the tests of the scoring (Dokumentasi.md sections 7.3 and 11.1).
//!
//! The golden values of the scoring are read from `tests/golden/scoring_golden.json` and never
//! written as literals in the tests, so that a change of the formula and a change of the golden
//! file are one change.

use std::path::PathBuf;

use serde_json::Value;

/// The node count of the anchor of the cases of the golden file.
///
/// The plan ratio of the golden file is a whole number, so the node count of a case is a whole
/// number as well.
pub const L0: u32 = 1000;

/// The golden file of the scoring.
#[must_use]
pub fn scoring_golden() -> Value {
    crate::golden("scoring_golden.json")
}

/// The tolerance of the golden file.
#[must_use]
pub fn tolerance() -> f64 {
    scoring_golden()["tolerance"]
        .as_f64()
        .expect("the golden file holds the tolerance")
}

/// One case of the golden file, by its name.
#[must_use]
pub fn case_of(golden: &Value, name: &str) -> Value {
    let cases = golden["cases"]
        .as_array()
        .expect("the golden file holds the cases");
    cases
        .iter()
        .find(|case| case["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("the golden file holds the case {name}"))
        .clone()
}

/// The raw score of one case of the golden file, with the gate of the case.
#[must_use]
pub fn score_of(case: &Value, gate_ok: bool) -> f64 {
    let r0 = case["r0"]
        .as_u64()
        .expect("the case holds the buffer count of the anchor");
    let r = case["r"]
        .as_u64()
        .expect("the case holds the buffer count of the candidate");
    let c0 = case["c0"]
        .as_f64()
        .expect("the case holds the planner cost of the anchor");
    let c = case["c"]
        .as_f64()
        .expect("the case holds the planner cost of the candidate");
    let index_ratio = case["index_ratio"]
        .as_f64()
        .expect("the case holds the index ratio");
    let l_over_l0 = case["l_over_l0"]
        .as_u64()
        .expect("the case holds a whole plan ratio");
    let node_count = u32::try_from(u64::from(L0) * l_over_l0).expect("the plan of the case fits");
    tera_scoring::raw_score(gate_ok, r0, r, c0, c, index_ratio, L0, node_count)
        .expect("the case of the golden file holds a valid anchor")
}

/// The values of one table of the golden file, sorted by the number of the key.
///
/// The keys of the tables of the golden file are the numbers of the ratios, and the order of the
/// table is the order of the keys of the file, so the values are sorted before they are read.
#[must_use]
pub fn sorted_values(table: &serde_json::Map<String, Value>) -> Vec<(f64, f64)> {
    let mut values: Vec<(f64, f64)> = table
        .iter()
        .map(|(key, expected)| {
            let ratio = key
                .parse::<f64>()
                .expect("the key of the golden file is a number");
            let expected = expected
                .as_f64()
                .expect("the golden file holds the value of the key");
            (ratio, expected)
        })
        .collect();
    values.sort_by(|left, right| left.0.total_cmp(&right.0));
    values
}

/// Every source file of the scoring crate.
#[must_use]
pub fn scoring_sources() -> Vec<PathBuf> {
    let root = crate::repo_root()
        .join("crates")
        .join("tera-scoring")
        .join("src");
    let mut files = Vec::new();
    let mut directories = vec![root];
    while let Some(directory) = directories.pop() {
        let entries = std::fs::read_dir(&directory)
            .unwrap_or_else(|error| panic!("the sources of the scoring crate: {error}"));
        for entry in entries {
            let path = entry
                .expect("the entry of the source directory is readable")
                .path();
            if path.is_dir() {
                directories.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}
