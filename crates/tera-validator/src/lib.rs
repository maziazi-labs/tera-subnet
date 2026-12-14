//! The validator of the walking skeleton (Dokumentasi.md sections 6.6 and 6.8).
//!
//! The skeleton runs one round: it reads the metagraph through its sidecar, signs one
//! request to one miner through the same sidecar, and submits the weights of the round
//! through the sidecar as well.

pub mod config;
pub mod evaluator;
pub mod miner_client;
pub mod round;
pub mod weights;
