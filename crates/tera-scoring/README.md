# tera-scoring

Pure scoring engine: gate, penalties, dedup, ranking, EMA, and the weight vector.

- Specification: Dokumentasi.md section 7.
- Work lane: `lane:core`.
- Status: the gate, the two penalties, and the raw score are built by CM-09, the deduplication by
  CM-10, and the tiering, the moving average, and the weight vector by CM-11. The constants of
  section 7.8 are in `src/constants.rs` (CM-03), the gate, the penalties, and the raw score are
  in `src/score.rs`, and the errors of the anchor are in `src/error.rs`.
- The public page of the formula is `docs/incentive-mechanism/scoring.md`.
