//! `no-manual-version`: version fields, the changelog, and the release manifest belong to release-please.

use crate::{Failure, git, repo_root};

const MANIFEST_FILES: [&str; 2] = ["CHANGELOG.md", ".release-please-manifest.json"];

/// Version declared in `[section]` of a TOML file, ignoring `version.workspace = true`.
pub fn toml_version(content: &str, section: &str) -> Option<String> {
    let mut current = String::new();
    for raw in content.lines() {
        let line = raw.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = name.trim().to_string();
            continue;
        }
        if current != section {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "version" {
            continue;
        }
        let value = value.trim();
        let inner = value.strip_prefix('"')?;
        let end = inner.find('"')?;
        return Some(inner[..end].to_string());
    }
    None
}

/// Top-level `"version"` string of a JSON object, ignoring nested objects.
pub fn json_version(content: &str) -> Option<String> {
    let chars: Vec<char> = content.chars().collect();
    let mut depth = 0_i32;
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '{' | '[' => depth += 1,
            '}' | ']' => depth -= 1,
            '"' => {
                let start = i + 1;
                i = start;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' {
                        i += 1;
                    }
                    i += 1;
                }
                let text: String = chars[start..i.min(chars.len())].iter().collect();
                if depth == 1 && text == "version" {
                    let mut j = i + 1;
                    while j < chars.len() && chars[j].is_whitespace() {
                        j += 1;
                    }
                    if chars.get(j) == Some(&':') {
                        j += 1;
                        while j < chars.len() && chars[j].is_whitespace() {
                            j += 1;
                        }
                        if chars.get(j) == Some(&'"') {
                            let value: String =
                                chars[j + 1..].iter().take_while(|c| **c != '"').collect();
                            return Some(value);
                        }
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

struct Watched {
    path: &'static str,
    read: fn(&str) -> Option<String>,
}

fn cargo_version(content: &str) -> Option<String> {
    toml_version(content, "workspace.package")
}

fn pyproject_version(content: &str) -> Option<String> {
    toml_version(content, "project")
}

const WATCHED: [Watched; 3] = [
    Watched {
        path: "Cargo.toml",
        read: cargo_version,
    },
    Watched {
        path: "sidecar/pyproject.toml",
        read: pyproject_version,
    },
    Watched {
        path: "web/package.json",
        read: json_version,
    },
];

/// True when a version moved from one value to another; a newly added field is allowed.
pub fn version_changed(before: Option<&str>, after: Option<&str>) -> bool {
    match (before, after) {
        (Some(b), Some(a)) => b != a,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// True when a release-please owned file is created for the first time: the bootstrap of V-4.
/// Editing a file that already exists is never a bootstrap.
pub fn is_bootstrap(exists_at_base: bool, in_diff: bool) -> bool {
    in_diff && !exists_at_base
}

fn parse_args(args: &[String]) -> Result<(Option<String>, bool), Failure> {
    let mut base = None;
    let mut allow = false;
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
            "--allow-release-bot" => allow = true,
            other => return Err(Failure::usage(format!("unknown option: {other}"))),
        }
    }
    Ok((base, allow))
}

pub fn run(args: &[String]) -> Result<(), Failure> {
    let (base, allow) = parse_args(args)?;
    let head_ref = std::env::var("GITHUB_HEAD_REF").unwrap_or_default();
    if allow || head_ref.starts_with("release-please--") {
        println!("no-manual-version: release bot branch, skipped");
        return Ok(());
    }
    let base = base.ok_or_else(|| Failure::usage("--base <ref> is required"))?;
    let merge_base = git(&["merge-base", &base, "HEAD"])?;
    let changed = git(&["diff", "--name-only", &merge_base])?;
    let changed: Vec<&str> = changed.lines().collect();
    let root = repo_root();
    let mut problems = Vec::new();
    for file in MANIFEST_FILES {
        if !changed.contains(&file) {
            continue;
        }
        let existed = git(&["show", &format!("{merge_base}:{file}")]).is_ok();
        if is_bootstrap(existed, true) {
            println!("no-manual-version: {file} is new, the release-please bootstrap of V-4");
            continue;
        }
        problems.push(format!("{file} is owned by release-please"));
    }
    for watched in &WATCHED {
        if !changed.contains(&watched.path) {
            continue;
        }
        let before = git(&["show", &format!("{merge_base}:{}", watched.path)]).ok();
        let now = std::fs::read_to_string(root.join(watched.path)).ok();
        let before = before.as_deref().and_then(watched.read);
        let after = now.as_deref().and_then(watched.read);
        if version_changed(before.as_deref(), after.as_deref()) {
            problems.push(format!(
                "{}: version changed from {:?} to {:?}",
                watched.path, before, after
            ));
        }
    }
    if problems.is_empty() {
        println!("no-manual-version: ok");
        return Ok(());
    }
    Err(Failure::check(format!(
        "no-manual-version: release-please owns versions.\n  {}",
        problems.join("\n  ")
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_requested_toml_section_only() {
        let text = "[package]\nversion = \"9.9.9\"\n\n[workspace.package]\nversion = \"0.0.0\" # seed\nedition = \"2024\"\n";
        assert_eq!(
            toml_version(text, "workspace.package").as_deref(),
            Some("0.0.0")
        );
        assert_eq!(toml_version(text, "package").as_deref(), Some("9.9.9"));
        assert_eq!(toml_version(text, "project"), None);
    }

    #[test]
    fn ignores_inherited_versions() {
        let text = "[package]\nversion.workspace = true\n";
        assert_eq!(toml_version(text, "package"), None);
    }

    #[test]
    fn reads_only_the_top_level_json_version() {
        let text = r#"{"name":"x","dependencies":{"version":"1.0.0"},"version":"0.1.0"}"#;
        assert_eq!(json_version(text).as_deref(), Some("0.1.0"));
        assert_eq!(
            json_version(r#"{"dependencies":{"version":"1.0.0"}}"#),
            None
        );
    }

    #[test]
    fn a_moved_version_is_a_change() {
        assert!(version_changed(Some("0.0.0"), Some("0.1.0")));
        assert!(version_changed(Some("0.0.0"), None));
        assert!(!version_changed(Some("0.0.0"), Some("0.0.0")));
        assert!(!version_changed(None, Some("0.0.0")));
    }

    #[test]
    fn only_a_new_file_is_a_bootstrap() {
        assert!(is_bootstrap(false, true));
        assert!(!is_bootstrap(true, true));
        assert!(!is_bootstrap(false, false));
        assert!(!is_bootstrap(true, false));
    }

    #[test]
    fn parses_options() {
        let args: Vec<String> = ["--base", "origin/main"]
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(
            parse_args(&args).ok(),
            Some((Some("origin/main".to_string()), false))
        );
        assert!(parse_args(&["--base".to_string()]).is_err());
        assert!(parse_args(&["--nope".to_string()]).is_err());
    }
}
