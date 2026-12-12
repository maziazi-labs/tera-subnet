//! `release-check`: run the one acceptance command that `release-gates.toml` lists for a version.

use std::process::Command;

use crate::{Failure, repo_root};

/// One `[[release]]` row of `release-gates.toml`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub target: String,
    pub gate: String,
    pub description: String,
}

fn parse_value(raw: &str) -> String {
    let raw = raw.trim();
    if let Some(rest) = raw.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(other) => out.push(other),
                    None => break,
                },
                other => out.push(other),
            }
        }
        return out;
    }
    if let Some(rest) = raw.strip_prefix('\'') {
        return rest.split('\'').next().unwrap_or_default().to_string();
    }
    raw.split('#').next().unwrap_or_default().trim().to_string()
}

/// Parse the `[[release]]` tables of `release-gates.toml`.
pub fn parse(text: &str) -> Result<Vec<Release>, String> {
    let mut rows: Vec<Release> = Vec::new();
    for (number, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[release]]" {
            rows.push(Release::default());
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("line {}: expected key = value", number + 1));
        };
        let Some(row) = rows.last_mut() else {
            return Err(format!(
                "line {}: key outside a [[release]] table",
                number + 1
            ));
        };
        let value = parse_value(value);
        match key.trim() {
            "version" => row.version = value,
            "target" => row.target = value,
            "gate" => row.gate = value,
            "description" => row.description = value,
            _ => {}
        }
    }
    for row in &rows {
        if row.version.is_empty() || row.gate.is_empty() {
            return Err("every [[release]] needs a version and a gate".to_string());
        }
    }
    Ok(rows)
}

fn parse_args(args: &[String]) -> Result<(String, bool, Option<String>), Failure> {
    let mut version = None;
    let mut dry = false;
    let mut file = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--dry-run" => dry = true,
            "--file" => {
                file = Some(
                    iter.next()
                        .ok_or_else(|| Failure::usage("--file needs a path"))?
                        .clone(),
                );
            }
            other if other.starts_with("--") => {
                return Err(Failure::usage(format!("unknown option: {other}")));
            }
            other => version = Some(other.to_string()),
        }
    }
    let version = version.ok_or_else(|| Failure::usage("release-check needs a version"))?;
    Ok((version, dry, file))
}

pub fn run(args: &[String]) -> Result<(), Failure> {
    let (version, dry, file) = parse_args(args)?;
    let root = repo_root();
    let path = file.map_or_else(|| root.join("release-gates.toml"), Into::into);
    let text = std::fs::read_to_string(&path).map_err(|e| {
        Failure::check(format!(
            "release-check: cannot read {}: {e}",
            path.display()
        ))
    })?;
    let rows = parse(&text).map_err(|e| Failure::check(format!("release-check: {e}")))?;
    let row = rows
        .iter()
        .find(|r| r.version == version)
        .ok_or_else(|| Failure::check(format!("release-check: no gate for version {version}")))?;
    if row.gate.contains("xtask release-check") {
        return Err(Failure::check(
            "release-check: a gate must not call release-check itself",
        ));
    }
    println!(
        "release {} (target {}): {}",
        row.version, row.target, row.description
    );
    println!("gate: {}", row.gate);
    if dry {
        println!("dry run: the gate was not executed");
        return Ok(());
    }
    let status = Command::new("sh")
        .arg("-c")
        .arg(&row.gate)
        .current_dir(&root)
        .status()
        .map_err(|e| Failure::check(format!("release-check: cannot run the gate: {e}")))?;
    if status.success() {
        println!("release-check: gate passed for {version}");
        Ok(())
    } else {
        Err(Failure::check(format!(
            "release-check: gate failed for {version} ({status})"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
# comment
[[release]]
version = "0.1.0"
target = "2026-12-18"
gate = "scripts/check_testnet.sh --skeleton"
description = "round trip"

[[release]]
version = "0.2.0"
gate = 'cargo nextest run -E "test(/^s[234]_/)"'
"#;

    #[test]
    fn parses_basic_and_literal_strings() {
        let rows = parse(SAMPLE).expect("parse");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].gate, "scripts/check_testnet.sh --skeleton");
        assert_eq!(rows[1].gate, "cargo nextest run -E \"test(/^s[234]_/)\"");
        assert_eq!(rows[1].target, "");
    }

    #[test]
    fn rejects_a_row_without_a_gate() {
        assert!(parse("[[release]]\nversion = \"1\"\n").is_err());
        assert!(parse("version = \"1\"\n").is_err());
    }

    #[test]
    fn parses_arguments() {
        let args: Vec<String> = ["0.1.0", "--dry-run"]
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(
            parse_args(&args).ok(),
            Some(("0.1.0".to_string(), true, None))
        );
        assert!(parse_args(&[]).is_err());
    }
}
