//! The chain double: the deadline block and the result seed of a round.

/// The error of the chain double.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SeedError {
    /// The deadline block is not finalized, so the result seed does not exist yet.
    NotFinalized,
}

/// A chain double: the state of the chain a round needs.
///
/// The result seed of a round only exists once the deadline block that carries it has
/// been finalized (Dokumentasi.md section 3.1). Before that moment the double answers
/// `SeedError::NotFinalized`, which is the state the test S1-e of section 11.1 needs.
#[derive(Clone, Debug, Default)]
pub struct FakeChain {
    finalized: bool,
    result_seed: [u8; 16],
}

impl FakeChain {
    /// A chain whose deadline block is not finalized yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A chain whose deadline block is finalized and carries the given result seed.
    #[must_use]
    pub fn with_deadline_block(result_seed: [u8; 16]) -> Self {
        Self {
            finalized: true,
            result_seed,
        }
    }

    /// The result seed of the round.
    ///
    /// # Errors
    ///
    /// Returns `SeedError::NotFinalized` while the deadline block is not finalized.
    pub fn derive_result_seed(&self) -> Result<[u8; 16], SeedError> {
        if self.finalized {
            Ok(self.result_seed)
        } else {
            Err(SeedError::NotFinalized)
        }
    }
}
