# tera-scoring

Pure, workload-agnostic Rust scoring kernel (`libm`-only floating point): gate, penalties, raw score, Sybil deduplication, tiering, hotkey-keyed EMA, weight vector, and champion updates.

- Specification: `Dokumentasi.md` section 7.
- Work lane: `lane:core`.
- Status (`v0.2.0`): built across CM-03 (`src/constants.rs`, `SCORING_VERSION = 5`), CM-09 (`src/score.rs`, `src/error.rs`), CM-10 (`src/dedup.rs`), and CM-11 (`src/tiers.rs`).
- Public documentation: `docs/incentive-mechanism/` (`scoring.md`, `dedup.md`, `tiers-and-champion.md`).
- Note: three `T-10` spec-test stubs in `crates/tera-spec-tests/tests/scoring_formula.rs` (lines 412 to 428) are scheduled to be filled and cleared from `tests/pending.toml` in `#21` before `v0.3.0`.
