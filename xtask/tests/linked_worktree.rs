//! In a linked worktree git exports `GIT_DIR` to a hook without `GIT_WORK_TREE`, and git then takes
//! the current directory for the root of the working tree. The commands must still see the whole
//! worktree when they run below its root, as the tests of `make verify` do in the pre-push hook.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A repository with one commit and a linked worktree, removed on drop.
struct Fixture {
    scratch: PathBuf,
}

impl Fixture {
    fn new(tag: &str) -> Self {
        let scratch = std::env::temp_dir().join(format!("xtask-{tag}-{}", std::process::id()));
        let main = scratch.join("main");
        // `docs-guard` asks for documentation when this path changes.
        let source = main.join("crates/tera-cli/src/main.rs");
        fs::create_dir_all(source.parent().expect("parent")).expect("create the source dir");
        fs::write(&source, "fn main() {}\n").expect("write the source");
        git(&main, &["init", "--quiet"]);
        git(&main, &["add", "."]);
        git(&main, &["commit", "--quiet", "--message", "test: base"]);
        git(&main, &["worktree", "add", "--quiet", "../linked"]);
        Self { scratch }
    }

    fn worktree(&self) -> PathBuf {
        self.scratch.join("linked")
    }

    /// Run xtask below the root of the worktree with the environment of a git hook.
    fn xtask_in_hook(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(args)
            .current_dir(self.worktree().join("crates"))
            .env("GIT_DIR", self.scratch.join("main/.git/worktrees/linked"))
            .env_remove("GIT_WORK_TREE")
            .output()
            .expect("run xtask")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.scratch);
    }
}

/// Run git in `dir` only: the variables of an outer hook would point it at the real repository.
fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
        .args(["-c", "commit.gpgsign=false", "-c", "core.hooksPath="])
        .args(args)
        .current_dir(dir)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn the_root_is_the_linked_worktree() {
    let fixture = Fixture::new("root");
    fs::write(fixture.worktree().join("stray.py"), "").expect("write the stray file");
    let out = fixture.xtask_in_hook(&["language-boundary"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "the scan starts at the root");
    assert!(stderr.contains("  stray.py"), "{stderr}");
}

#[test]
fn an_unchanged_linked_worktree_has_no_diff() {
    let fixture = Fixture::new("diff");
    let out = fixture.xtask_in_hook(&["docs-guard", "--base", "HEAD"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
}
