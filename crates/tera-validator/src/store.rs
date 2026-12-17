//! The persistent store of the validator (Dokumentasi.md section 6.10).
//!
//! The store keeps three kinds of state under `PGFIN_STORE_DIR`: the record of every round
//! under `rounds/`, the champion of every task under `champions/`, and the exponential moving
//! average of the tiers under `ema.json`. Every file is written atomically, so a validator that
//! is killed while it writes never reads a half-written file.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tera_core::types::{Champion, RoundRecord};
use thiserror::Error;

/// The name of the directory of the rounds.
pub const ROUNDS_DIR: &str = "rounds";

/// The name of the directory of the champions.
pub const CHAMPIONS_DIR: &str = "champions";

/// The name of the file of the exponential moving average.
pub const EMA_FILE: &str = "ema.json";

/// Why the store cannot be read or written.
#[derive(Debug, Error)]
pub enum StoreError {
    /// The file cannot be read or written.
    #[error("the store of the validator: {0}")]
    Io(#[from] std::io::Error),
    /// The record of a round is not valid JSON.
    #[error("the record of the round {round_id} is not valid: {source}")]
    Record {
        /// The round the record belongs to.
        round_id: u64,
        /// The error of the parser.
        #[source]
        source: serde_json::Error,
    },
    /// The champion of a task is not valid JSON.
    #[error("the champion of the task {task_id} is not valid: {source}")]
    Champion {
        /// The task the champion belongs to.
        task_id: String,
        /// The error of the parser.
        #[source]
        source: serde_json::Error,
    },
    /// The state of the exponential moving average is not valid JSON.
    #[error("the state of the exponential moving average is not valid: {0}")]
    Ema(#[source] serde_json::Error),
    /// The name of a task cannot be a file name.
    #[error("the task {0} cannot be a file name")]
    BadTaskId(String),
}

/// The state of the exponential moving average of the tiers (section 6.10).
///
/// The weight of every hotkey of every tier lives in `ema.json`, and so does the round every
/// tier was last updated in. A validator that starts without the file starts every hotkey at
/// zero and writes `ema_cold_start = true` into the next record.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmaState {
    /// The weight of every hotkey, by tier.
    pub tiers: BTreeMap<String, BTreeMap<String, f64>>,
    /// The round every tier was last updated in.
    pub last_update_round: BTreeMap<String, u64>,
}

impl EmaState {
    /// The state without any tier.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The weights of one tier.
    #[must_use]
    pub fn tier(&self, tier: &str) -> BTreeMap<String, f64> {
        self.tiers.get(tier).cloned().unwrap_or_default()
    }

    /// Whether the state holds no tier.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tiers.is_empty()
    }
}

/// The store of the validator (section 6.10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    /// The directory of the store.
    root: PathBuf,
}

impl Store {
    /// The store of a directory.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The directory of the store.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The file of the record of a round.
    #[must_use]
    pub fn round_path(&self, round_id: u64) -> PathBuf {
        self.root.join(ROUNDS_DIR).join(format!("{round_id}.json"))
    }

    /// The file of the champion of a task.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::BadTaskId`] when the name of the task cannot be a file name.
    pub fn champion_path(&self, task_id: &str) -> Result<PathBuf, StoreError> {
        if task_id.is_empty()
            || task_id.contains('/')
            || task_id.contains('\\')
            || task_id.contains("..")
        {
            return Err(StoreError::BadTaskId(task_id.to_string()));
        }
        Ok(self
            .root
            .join(CHAMPIONS_DIR)
            .join(format!("{task_id}.json")))
    }

    /// The file of the state of the exponential moving average.
    #[must_use]
    pub fn ema_path(&self) -> PathBuf {
        self.root.join(EMA_FILE)
    }

    /// Write a file atomically.
    ///
    /// The bytes go into a temporary file next to the target, the file is flushed to the disk,
    /// and the temporary file is renamed over the target. A validator that is killed while it
    /// writes leaves the old file in place.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Io`] when the directory cannot be created or the file cannot be
    /// written.
    pub fn write_atomic(&self, path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
        let directory = path.parent().ok_or_else(|| {
            StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "the file has no directory",
            ))
        })?;
        fs::create_dir_all(directory)?;
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(".tmp");
        let temporary = PathBuf::from(temporary);
        {
            let mut file = fs::File::create(&temporary)?;
            file.write_all(bytes)?;
            file.sync_all()?;
        }
        fs::rename(&temporary, path)?;
        sync_directory(directory);
        Ok(())
    }

    /// Write the record of a round.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the record cannot be serialized or written.
    pub fn save_round(&self, record: &RoundRecord) -> Result<(), StoreError> {
        let bytes = serde_json::to_vec_pretty(record).map_err(|error| StoreError::Record {
            round_id: record.round_id,
            source: error,
        })?;
        self.write_atomic(&self.round_path(record.round_id), &bytes)
    }

    /// Read the record of a round.
    ///
    /// A round that was not recorded yet is no error, so a repeated run can tell that
    /// there is no record to return.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the file cannot be read or is not a record.
    pub fn load_round(&self, round_id: u64) -> Result<Option<RoundRecord>, StoreError> {
        let path = self.round_path(round_id);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(StoreError::Io(error)),
        };
        serde_json::from_str(&text)
            .map(Some)
            .map_err(|source| StoreError::Record { round_id, source })
    }

    /// Write the champion of a task.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the champion cannot be serialized or written.
    pub fn save_champion(&self, champion: &Champion) -> Result<(), StoreError> {
        let path = self.champion_path(&champion.task_id)?;
        let bytes = serde_json::to_vec_pretty(champion).map_err(|source| StoreError::Champion {
            task_id: champion.task_id.clone(),
            source,
        })?;
        self.write_atomic(&path, &bytes)
    }

    /// Read the champion of a task.
    ///
    /// A validator without a champion starts without one, so a missing file is no error.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the file cannot be read or is not a champion.
    pub fn load_champion(&self, task_id: &str) -> Result<Option<Champion>, StoreError> {
        let path = self.champion_path(task_id)?;
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(StoreError::Io(error)),
        };
        serde_json::from_str(&text)
            .map(Some)
            .map_err(|source| StoreError::Champion {
                task_id: task_id.to_string(),
                source,
            })
    }

    /// Write the state of the exponential moving average.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the state cannot be serialized or written.
    pub fn save_ema(&self, state: &EmaState) -> Result<(), StoreError> {
        let bytes = serde_json::to_vec_pretty(state).map_err(StoreError::Ema)?;
        self.write_atomic(&self.ema_path(), &bytes)
    }

    /// Read the state of the exponential moving average.
    ///
    /// A validator without the file starts every hotkey at zero. The atomic write makes a
    /// torn file nearly impossible, but a corrupt file is repaired to an empty state and
    /// reported, so that one bad write does not stop every round.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the file cannot be read.
    pub fn load_ema(&self) -> Result<EmaState, StoreError> {
        let path = self.ema_path();
        // The bytes are read raw, so that a file that is not UTF-8 text is repaired like
        // any other corrupt state instead of failing the read as an I/O error.
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(EmaState::new());
            }
            Err(error) => return Err(StoreError::Io(error)),
        };
        serde_json::from_slice(&bytes).or_else(|error| {
            eprintln!(
                "tera-validator: the state of the average {} is not valid ({error}); it is reset to an empty average",
                path.display()
            );
            Ok(EmaState::new())
        })
    }
}

/// Flush the directory of a file, so that the rename itself reaches the disk.
fn sync_directory(directory: &Path) {
    if let Ok(handle) = fs::File::open(directory) {
        let _ = handle.sync_all();
    }
}

#[cfg(test)]
mod tests {
    use tera_core::types::Champion;
    use tera_core::wire::Solution;

    use super::{EmaState, Store, StoreError};

    /// A store of a directory that does not exist yet.
    fn store_of_a_new_directory(name: &str) -> (Store, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("tera-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        (Store::new(&root), root)
    }

    #[test]
    fn the_paths_follow_the_section_6_10() {
        let (store, root) = store_of_a_new_directory("paths");
        assert_eq!(store.round_path(12), root.join("rounds").join("12.json"));
        assert_eq!(
            store.champion_path("tpch_q09_profit_measure").unwrap(),
            root.join("champions").join("tpch_q09_profit_measure.json")
        );
        assert_eq!(store.ema_path(), root.join("ema.json"));
    }

    #[test]
    fn a_task_that_cannot_be_a_file_name_is_refused() {
        let (store, root) = store_of_a_new_directory("names");
        assert!(matches!(
            store.champion_path("../escape"),
            Err(StoreError::BadTaskId(_))
        ));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_file_is_written_atomically_and_read_back() {
        let (store, root) = store_of_a_new_directory("atomic");
        store
            .write_atomic(&root.join("a").join("b.txt"), b"hello")
            .expect("the file is written");

        assert_eq!(
            std::fs::read(root.join("a").join("b.txt")).unwrap(),
            b"hello".to_vec()
        );
        assert!(!root.join("a").join("b.txt.tmp").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_champion_of_a_task_is_kept_and_read_back() {
        let (store, root) = store_of_a_new_directory("champion");
        assert!(store.load_champion("task").unwrap().is_none());

        let champion = Champion {
            task_id: "task".to_string(),
            solution: Solution {
                rewritten_sql: "SELECT 1".to_string(),
                new_indexes: Vec::new(),
            },
            r: 1_000,
            round_id: 3,
            rounds_unchanged: 0,
        };
        store
            .save_champion(&champion)
            .expect("the champion is written");

        assert_eq!(store.load_champion("task").unwrap(), Some(champion));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_corrupt_state_of_the_average_is_reset_to_an_empty_one() {
        let (store, root) = store_of_a_new_directory("ema-corrupt");
        std::fs::create_dir_all(&root).expect("the directory is made");
        std::fs::write(store.ema_path(), b"{ this is not the state").expect("the file is written");

        let state = store
            .load_ema()
            .expect("a corrupt average does not stop the round");

        assert!(state.is_empty(), "the corrupt average is empty again");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_state_of_the_average_that_is_not_utf8_is_reset_to_an_empty_one() {
        let (store, root) = store_of_a_new_directory("ema-not-utf8");
        std::fs::create_dir_all(&root).expect("the directory is made");
        std::fs::write(store.ema_path(), [0xff_u8, 0xfe, 0x00, 0x80]).expect("the file is written");

        let state = store
            .load_ema()
            .expect("a non-UTF-8 average does not fail the read");

        assert!(state.is_empty(), "the non-UTF-8 average is empty again");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_state_of_the_average_starts_empty_and_is_read_back() {
        let (store, root) = store_of_a_new_directory("ema");
        let state = store.load_ema().expect("the state is read");
        assert!(state.is_empty());

        let mut state = EmaState::new();
        state
            .tiers
            .entry("analytical".to_string())
            .or_default()
            .insert("hotkey".to_string(), 0.5);
        state.last_update_round.insert("analytical".to_string(), 7);
        store.save_ema(&state).expect("the state is written");

        assert_eq!(store.load_ema().unwrap(), state);
        let _ = std::fs::remove_dir_all(&root);
    }
}
