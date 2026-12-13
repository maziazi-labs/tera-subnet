//! Pure scoring engine: gate, penalties, dedup, ranking, EMA, and the weight vector.
//!
//! Specification: Dokumentasi.md section 7. Work lane: lane:core. Built by CM-09 to CM-11.

pub mod constants;
pub mod dedup;
pub mod error;
pub mod score;
pub mod tiers;

pub use dedup::{ChampionRef, Deduped, ScoredEntry, dedup, lottery_key};
pub use error::ScoreError;
pub use score::{hard_cap_reason, p_penalty, raw_score, x_penalty};
pub use tiers::{combine_tiers, ema_update, next_champion, tier_weights, weight_vector};
