//! The legacy guard (Dokumentasi.md section 11.3).
//!
//! The guard scans the source of the repository for the names of the legacy API of the
//! Bittensor SDK, so that a call to it cannot enter the code unnoticed.
//!
//! The names are built from fragments at run time: the guard scans every Rust file of the
//! repository, this one included, so a name written in full here would be a finding in this
//! file.
//!
//! The scan covers `crates/**/*.rs`, `sidecar/src/**/*.py`, `deploy/**`, `Dockerfile`,
//! `.github/**`, and `tests/fixtures/**`. The comments are scanned too. `docs/`,
//! `Dokumentasi.md`, and `tooling/prototypes/` are not scanned.
//!
//! One kind of occurrence is an exception: a forbidden name inside the quoted pattern of a
//! search command names the phrase instead of using it. The writing-rule scan of the pipeline
//! holds the list of the banned phrases of the public text, and that list holds one of the
//! names of this guard. The exception needs the quoted pattern and the search command on the
//! same line, so that a name in a comment or in a string of the code is still a finding.

use std::fs;
use std::path::{Path, PathBuf};

use tera_spec_tests::repo_root;

/// A finding: a file of the repository, the line, and the name that was found.
#[derive(Debug)]
struct Finding {
    /// The path of the file, relative to the root of the repository.
    file: String,
    /// The line of the file, counted from one.
    line: usize,
    /// The name of the legacy API that was found.
    pattern: String,
}

/// The parts of a name of the legacy API, joined at run time.
fn join(parts: &[&str]) -> String {
    parts.concat()
}

/// The names of the legacy API that count only as a whole word.
fn legacy_words() -> Vec<String> {
    vec![
        join(&["Ax", "on"]),
        join(&["Dendr", "ite"]),
        join(&["Synap", "se"]),
        join(&["Streaming", "Synap", "se"]),
    ]
}

/// The names of the legacy API that count anywhere in a line.
fn legacy_literals() -> Vec<String> {
    vec![
        join(&["bittensor", "_cli"]),
        join(&["bittensor", "-cli"]),
        join(&["bittensor", "_wallet"]),
        join(&["bt", ".subtensor("]),
        join(&["X", "-BT", "-"]),
        join(&["bt", "_header_"]),
        join(&["bt", ".Keypair"]),
        join(&["weight", "_utils"]),
        join(&["bt", ".set_weights"]),
        join(&["commit", "_weights("]),
        join(&["reveal", "_weights("]),
    ]
}

/// The files the guard scans, as paths relative to the root of the repository.
fn scanned_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect(root, "crates", Some("rs"), &mut files);
    collect(root, "sidecar/src", Some("py"), &mut files);
    collect(root, "deploy", None, &mut files);
    collect(root, ".github", None, &mut files);
    collect(root, "tests/fixtures", None, &mut files);
    let dockerfile = root.join("Dockerfile");
    if dockerfile.is_file() {
        files.push(dockerfile);
    }
    files.sort();
    files
}

/// The files under the directory, with the given extension or every file when it is none.
fn collect(root: &Path, directory: &str, extension: Option<&str>, files: &mut Vec<PathBuf>) {
    walk(&root.join(directory), extension, files);
}

/// The files under the directory, recursively.
fn walk(directory: &Path, extension: Option<&str>, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, extension, files);
        } else if holds_extension(&path, extension) {
            files.push(path);
        }
    }
}

/// Whether the file has the extension, or any extension when it is none.
fn holds_extension(path: &Path, extension: Option<&str>) -> bool {
    match extension {
        None => true,
        Some(wanted) => path
            .extension()
            .and_then(|found| found.to_str())
            .is_some_and(|found| found.eq_ignore_ascii_case(wanted)),
    }
}

/// The findings of the whole repository.
fn scan(root: &Path) -> Vec<Finding> {
    let mut findings = Vec::new();
    for file in scanned_files(root) {
        let Ok(bytes) = fs::read(&file) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let relative = relative_path(root, &file);
        scan_text(&relative, &text, &mut findings);
        if relative.starts_with("sidecar/src") {
            scan_calls(&relative, &text, &mut findings);
        }
    }
    findings
}

/// The path of the file, relative to the root of the repository.
fn relative_path(root: &Path, file: &Path) -> String {
    file.strip_prefix(root)
        .unwrap_or(file)
        .to_string_lossy()
        .replace('\\', "/")
}

/// The findings of one file.
fn scan_text(relative: &str, text: &str, findings: &mut Vec<Finding>) {
    let words = legacy_words();
    let literals = legacy_literals();
    for (number, line) in text.lines().enumerate() {
        for word in &words {
            if let Some(index) = find_whole_word(line, word)
                && !is_a_search_pattern(line, index)
            {
                findings.push(Finding {
                    file: relative.to_string(),
                    line: number + 1,
                    pattern: word.clone(),
                });
            }
        }
        for literal in &literals {
            if let Some(index) = line.find(literal.as_str())
                && !is_a_search_pattern(line, index)
            {
                findings.push(Finding {
                    file: relative.to_string(),
                    line: number + 1,
                    pattern: literal.clone(),
                });
            }
        }
    }
}

/// The spans of the line that hold a quoted text.
fn quoted_spans(line: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = None;
    for (index, character) in line.char_indices() {
        if character == '\'' || character == '"' {
            match start.take() {
                Some(begin) => spans.push((begin, index)),
                None => start = Some(index),
            }
        }
    }
    spans
}

/// Whether the occurrence is inside the quoted pattern of a search command.
fn is_a_search_pattern(line: &str, index: usize) -> bool {
    if !line.contains("grep ") {
        return false;
    }
    quoted_spans(line)
        .iter()
        .any(|(start, end)| index > *start && index < *end)
}

/// Where the text holds the word, and not only a part of a longer name.
fn find_whole_word(text: &str, word: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut start = 0;
    while let Some(found) = text[start..].find(word) {
        let index = start + found;
        let before = index
            .checked_sub(1)
            .is_none_or(|at| !bytes[at].is_ascii_alphabetic());
        let after = bytes
            .get(index + word.len())
            .is_none_or(|byte| !byte.is_ascii_alphabetic());
        if before && after {
            return Some(index);
        }
        start = index + 1;
    }
    None
}

/// The calls of the sidecar that have to name the network.
fn scan_calls(relative: &str, text: &str, findings: &mut Vec<Finding>) {
    for name in ["Subtensor(", "Client("] {
        let mut start = 0;
        while let Some(found) = text[start..].find(name) {
            let index = start + found;
            let opening = index + name.len() - 1;
            if !call_text(text, opening).contains("network=") {
                findings.push(Finding {
                    file: relative.to_string(),
                    line: line_of(text, index),
                    pattern: format!("{name} without a network argument"),
                });
            }
            start = index + name.len();
        }
    }
}

/// The text of a call, from its opening parenthesis to the closing one.
fn call_text(text: &str, opening: usize) -> &str {
    let mut depth = 0usize;
    for (offset, character) in text[opening..].char_indices() {
        match character {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return &text[opening..opening + offset];
                }
            }
            _ => {}
        }
    }
    &text[opening..]
}

/// The line of the text that holds the index, counted from one.
fn line_of(text: &str, index: usize) -> usize {
    text[..index].matches('\n').count() + 1
}

/// The findings as a text, one line each.
fn report(findings: &[Finding]) -> String {
    findings
        .iter()
        .map(|finding| {
            format!(
                "{}:{}: the forbidden name {}",
                finding.file, finding.line, finding.pattern
            )
        })
        .collect::<Vec<String>>()
        .join("\n")
}

/// The guard of the legacy API (Dokumentasi.md section 11.3).
#[test]
fn no_legacy() {
    let findings = scan(&repo_root());
    assert!(
        findings.is_empty(),
        "the legacy API is still in the repository:\n{}",
        report(&findings)
    );
}
