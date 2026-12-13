//! The sandbox double: the scripted measurement of a parameter set.

use std::collections::BTreeMap;

/// The measurement of one parameter set (Dokumentasi.md section 8.4 step 6).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measurement {
    /// The wall time of the statement, in milliseconds.
    pub total_ms: f64,
    /// The number of the blocks that came from the shared buffer.
    pub shared_hit_blocks: u64,
    /// The number of the blocks that had to be read.
    pub read_blocks: u64,
}

/// The error of the sandbox double.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SandboxError {
    /// The double has no scripted measurement for this parameter set.
    NotScripted(String),
}

/// A sandbox double: the scripted measurement of every parameter set.
///
/// The double counts the opens, so a test can prove that no container was opened for a
/// candidate the guard rejected before the sandbox (section 8.4 step 1).
#[derive(Clone, Debug, Default)]
pub struct FakeSandbox {
    measurements: BTreeMap<String, Measurement>,
    opens: usize,
}

impl FakeSandbox {
    /// A sandbox without a scripted measurement.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Script the measurement of one parameter set.
    pub fn script(&mut self, set: &str, measurement: Measurement) -> &mut Self {
        self.measurements.insert(set.to_owned(), measurement);
        self
    }

    /// Open the sandbox, the way the evaluator of section 8.4 step 3 does.
    pub fn open(&mut self) {
        self.opens += 1;
    }

    /// The number of times the sandbox was opened.
    #[must_use]
    pub fn opens(&self) -> usize {
        self.opens
    }

    /// The scripted measurement of one parameter set.
    ///
    /// # Errors
    ///
    /// Returns `SandboxError::NotScripted` when the double has no measurement for the set.
    pub fn measure(&self, set: &str) -> Result<Measurement, SandboxError> {
        self.measurements
            .get(set)
            .copied()
            .ok_or_else(|| SandboxError::NotScripted(set.to_owned()))
    }
}
