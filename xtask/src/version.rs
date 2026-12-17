//! `no-manual-version`: version fields, the changelog, and the release manifest belong to release-please.

use std::collections::BTreeMap;
use std::path::Path;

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

const WATCHED: [Watched; 2] = [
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

/// Version map of `.release-please-manifest.json`: package path -> version.
pub fn manifest_versions(content: &str) -> Option<BTreeMap<String, String>> {
    let value: serde_json::Value = serde_json::from_str(content).ok()?;
    let object = value.as_object()?;
    Some(
        object
            .iter()
            .filter_map(|(path, version)| {
                version
                    .as_str()
                    .map(|version| (path.clone(), version.to_string()))
            })
            .collect(),
    )
}

/// Seeding new member paths at the repository version is the V-4 bootstrap; moving or
/// dropping an existing entry is not.
pub fn manifest_seed_only(
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
) -> bool {
    let Some(version) = before.get(".").or_else(|| before.values().next()) else {
        return false;
    };
    before
        .iter()
        .all(|(path, value)| after.get(path) == Some(value))
        && after
            .iter()
            .all(|(path, value)| before.contains_key(path) || value == version)
        && after.len() >= before.len()
}

/// A member manifest's literal version moved, resolving inherited versions against the base
/// workspace version.
pub fn member_version_changed(before: &str, base_workspace: Option<&str>, after: &str) -> bool {
    let before_version = toml_version(before, "package").or_else(|| {
        before
            .lines()
            .any(|line| line.trim() == "version.workspace = true")
            .then(|| base_workspace.map(str::to_string))
            .flatten()
    });
    let after_version = toml_version(after, "package");
    version_changed(before_version.as_deref(), after_version.as_deref())
}

fn member_manifest(path: &str) -> bool {
    path == "xtask/Cargo.toml"
        || (path.starts_with("crates/")
            && path.ends_with("/Cargo.toml")
            && path.matches('/').count() == 2)
}

fn members_carry_version(root: &Path, version: &str) -> bool {
    let literal = |path: &Path| {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| toml_version(&text, "package"))
    };
    if literal(&root.join("xtask/Cargo.toml")).as_deref() != Some(version) {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(root.join("crates")) else {
        return false;
    };
    let mut seen = false;
    for entry in entries.flatten() {
        let manifest = entry.path().join("Cargo.toml");
        if !manifest.is_file() {
            continue;
        }
        seen = true;
        if literal(&manifest).as_deref() != Some(version) {
            return false;
        }
    }
    seen
}

/// A root workspace version may only disappear when every member now carries it literally.
pub fn root_version_changed(
    before: Option<&str>,
    after: Option<&str>,
    members_match: bool,
) -> bool {
    match (before, after) {
        (Some(before), Some(after)) => before != after,
        (Some(_), None) => !members_match,
        _ => false,
    }
}

fn manifest_bootstrap(merge_base: &str, root: &Path, file: &str) -> bool {
    let before = git(&["show", &format!("{merge_base}:{file}")]).ok();
    let now = std::fs::read_to_string(root.join(file)).ok();
    let (Some(before), Some(now)) = (
        before.as_deref().and_then(manifest_versions),
        now.as_deref().and_then(manifest_versions),
    ) else {
        return false;
    };
    manifest_seed_only(&before, &now)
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
        if file == ".release-please-manifest.json" && manifest_bootstrap(&merge_base, &root, file) {
            println!("no-manual-version: {file} seeds workspace members at the repository version");
            continue;
        }
        problems.push(format!("{file} is owned by release-please"));
    }
    let base_root = git(&["show", &format!("{merge_base}:Cargo.toml")]).ok();
    let base_workspace = base_root.as_deref().and_then(cargo_version);
    if changed.contains(&"Cargo.toml") {
        let now = std::fs::read_to_string(root.join("Cargo.toml")).ok();
        let after = now.as_deref().and_then(cargo_version);
        let members_match = base_workspace
            .as_deref()
            .is_some_and(|version| members_carry_version(&root, version));
        if root_version_changed(base_workspace.as_deref(), after.as_deref(), members_match) {
            problems.push(format!(
                "Cargo.toml: version changed from {base_workspace:?} to {after:?}"
            ));
        }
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
    for file in changed.iter().copied().filter(|file| member_manifest(file)) {
        let before = git(&["show", &format!("{merge_base}:{file}")]).unwrap_or_default();
        let now = std::fs::read_to_string(root.join(file)).unwrap_or_default();
        if member_version_changed(&before, base_workspace.as_deref(), &now) {
            problems.push(format!("{file}: [package] version changed"));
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
    fn a_root_removal_needs_the_members_to_carry_the_version() {
        assert!(!root_version_changed(Some("1.1.0-rc.1"), None, true));
        assert!(root_version_changed(Some("1.1.0-rc.1"), None, false));
        assert!(root_version_changed(
            Some("1.1.0-rc.1"),
            Some("9.9.9"),
            true
        ));
        assert!(!root_version_changed(None, Some("1.1.0-rc.1"), false));
    }

    #[test]
    fn a_member_replacement_keeps_the_version() {
        let before = "[package]\nname = \"x\"\nversion.workspace = true\n";
        let after = "[package]\nname = \"x\"\nversion = \"1.1.0-rc.1\"\n";
        assert!(!member_version_changed(before, Some("1.1.0-rc.1"), after));
        assert!(member_version_changed(
            before,
            Some("1.1.0-rc.1"),
            &after.replace("1.1.0-rc.1", "9.9.9")
        ));
        assert!(member_version_changed(
            after,
            None,
            "[package]\nversion = \"9.9.9\"\n"
        ));
        assert!(!member_version_changed(after, None, after));
    }

    #[test]
    fn seeding_member_paths_in_the_manifest_is_a_bootstrap() {
        let before: BTreeMap<String, String> = [(".".to_string(), "1.1.0-rc.1".to_string())]
            .into_iter()
            .collect();
        let mut after = before.clone();
        after.insert("crates/x".to_string(), "1.1.0-rc.1".to_string());
        assert!(manifest_seed_only(&before, &after));
        let mut moved = after.clone();
        moved.insert("crates/x".to_string(), "9.9.9".to_string());
        assert!(!manifest_seed_only(&before, &moved));
        let mut bumped_after = before.clone();
        bumped_after.insert(".".to_string(), "9.9.9".to_string());
        bumped_after.insert("crates/x".to_string(), "9.9.9".to_string());
        assert!(!manifest_seed_only(&before, &bumped_after));
        assert!(!manifest_seed_only(&after, &before));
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
