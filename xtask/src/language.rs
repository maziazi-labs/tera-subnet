//! `language-boundary`: Python files may exist only in `sidecar/` and `tooling/prototypes/`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::Failure;

const SKIPPED_DIRS: [&str; 7] = [
    ".git",
    "target",
    "node_modules",
    ".venv",
    "venv",
    "__pycache__",
    "site-packages",
];
const ALLOWED_PREFIXES: [&str; 2] = ["sidecar", "tooling/prototypes"];

fn is_allowed(relative: &Path) -> bool {
    ALLOWED_PREFIXES
        .iter()
        .any(|prefix| relative.starts_with(prefix))
}

fn walk(root: &Path, dir: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        let name = entry.file_name();
        if file_type.is_dir() {
            if SKIPPED_DIRS.iter().any(|skipped| name == *skipped) {
                continue;
            }
            walk(root, &path, found)?;
        } else if path.extension().is_some_and(|ext| ext == "py") {
            let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            if !is_allowed(&relative) {
                found.push(relative);
            }
        }
    }
    Ok(())
}

/// Python files outside the allowed directories, relative to `root`, sorted.
pub fn find_violations(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    walk(root, root, &mut found)?;
    found.sort();
    Ok(found)
}

pub fn run() -> Result<(), Failure> {
    let root = crate::repo_root();
    let found = find_violations(&root).map_err(|e| {
        Failure::check(format!(
            "language-boundary: cannot scan {}: {e}",
            root.display()
        ))
    })?;
    if found.is_empty() {
        println!("language-boundary: ok");
        return Ok(());
    }
    let list: Vec<String> = found.iter().map(|p| format!("  {}", p.display())).collect();
    Err(Failure::check(format!(
        "language-boundary: Python outside sidecar/ and tooling/prototypes/:\n{}",
        list.join("\n")
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn scratch(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("xtask-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).expect("create scratch dir");
        dir
    }

    fn touch(root: &Path, relative: &str) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().expect("parent")).expect("create parent");
        fs::write(path, "").expect("write file");
    }

    #[test]
    fn allows_sidecar_and_prototypes() {
        let root = scratch("allow");
        touch(&root, "sidecar/src/a.py");
        touch(&root, "tooling/prototypes/sql/b.py");
        assert_eq!(find_violations(&root).expect("scan"), Vec::<PathBuf>::new());
        fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn rejects_python_elsewhere_and_skips_vendor_dirs() {
        let root = scratch("reject");
        touch(&root, "crates/c.py");
        touch(&root, "scripts/helper.py");
        touch(&root, "web/node_modules/d.py");
        touch(&root, "target/e.py");
        touch(&root, "sidecar/.venv/f.py");
        let found = find_violations(&root).expect("scan");
        assert_eq!(
            found,
            vec![
                PathBuf::from("crates/c.py"),
                PathBuf::from("scripts/helper.py")
            ]
        );
        fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn a_prefix_lookalike_is_not_allowed() {
        let root = scratch("lookalike");
        touch(&root, "sidecar-extra/a.py");
        assert_eq!(
            find_violations(&root).expect("scan"),
            vec![PathBuf::from("sidecar-extra/a.py")]
        );
        fs::remove_dir_all(root).expect("cleanup");
    }
}
