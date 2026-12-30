//! The validator of the subnet (Dokumentasi.md sections 6.6, 6.8, and 6.10).
//!
//! The validator runs one round at a time: it reads the metagraph through its sidecar,
//! it asks every miner of the subnet, it measures the answers in the sandbox, it scores
//! them, it ratchets the champion of the task, and it submits the weights of the round
//! through the sidecar as well.

pub mod config;
pub mod evaluator;
pub mod miner_client;
pub mod round;
pub mod service;
pub mod skeleton;
pub mod ss58;
pub mod store;
pub mod tasks;
pub mod weights;
