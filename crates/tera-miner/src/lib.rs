//! The miner service (Dokumentasi.md sections 5.1, 5.2, 6.2, and 6.8).
//!
//! The miner answers `POST /v1/optimize` with a solution and serves `GET /healthz`.
//! Every `/v1/*` request is signed with `btauth/1`; the sidecar of the miner verifies
//! the signature, and the caller policy is applied here, in Rust, from the metagraph
//! snapshot.
//!
//! The answer of a round is cached by the task and the round, so that every validator of the
//! round receives the same solution (section 3.3).

pub mod cache;
pub mod check;
pub mod config;
pub mod error;
pub mod llm;
pub mod service;
pub mod strategy;
