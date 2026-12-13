//! Test-only crate: protected spec tests, fakes, and the pending-test macro.
//!
//! Specification: Dokumentasi.md section 11. Work lane: lane:core. Built by CM-06 to CM-08 and CM-12.
//!
//! A test that covers code that does not exist yet is listed in `tests/pending.toml`. Such a
//! test passes while its body panics; when the feature lands, the body stops panicking, the
//! run fails with "now passes: remove ... from tests/pending.toml", and the implementer
//! deletes the line in the same pull request (section 12.3).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub mod corpus;
pub mod fakes;
pub mod scoring;

/// The root of the repository, from the manifest of this crate.
#[must_use]
pub fn repo_root() -> PathBuf {
    /// The directory of this crate.
    const CRATE: &str = env!("CARGO_MANIFEST_DIR");
    Path::new(CRATE)
        .parent()
        .and_then(Path::parent)
        .map_or_else(|| PathBuf::from(CRATE), Path::to_path_buf)
}

/// The pending table: every test that covers code that does not exist yet.
#[must_use]
pub fn pending_table() -> BTreeMap<String, String> {
    let path = repo_root().join("tests").join("pending.toml");
    let Ok(text) = std::fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    toml::from_str(&text).unwrap_or_default()
}

/// The id of one test: the name of the file without its extension and the name of the test.
#[must_use]
pub fn test_id(file: &str, name: &str) -> String {
    let stem = Path::new(file)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(file);
    format!("{stem}::{name}")
}

/// The task of a pending test, if the test is pending.
#[must_use]
pub fn pending_entry(id: &str) -> Option<String> {
    pending_table().get(id).cloned()
}

/// One golden file of the repository.
#[must_use]
pub fn golden(name: &str) -> serde_json::Value {
    let path = repo_root().join("tests").join("golden").join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("the golden file {}: {error}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("the golden file {}: {error}", path.display()))
}

/// Run one spec test.
///
/// A test that is listed in `tests/pending.toml` passes while its body panics, and fails when
/// the body stops panicking: the feature landed and the line has to go (section 12.3). A test
/// that is not listed runs its body as it is.
#[macro_export]
macro_rules! spec_test {
    ($name:ident, $body:block) => {
        #[test]
        fn $name() {
            let id = $crate::test_id(file!(), stringify!($name));
            match $crate::pending_entry(&id) {
                Some(task) => {
                    let previous = std::panic::take_hook();
                    std::panic::set_hook(Box::new(|_| {}));
                    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| $body));
                    std::panic::set_hook(previous);
                    if outcome.is_ok() {
                        panic!("now passes: remove {id} from tests/pending.toml (task {task})");
                    }
                }
                None => $body,
            }
        }
    };
}
