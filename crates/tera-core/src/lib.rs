//! Wire types, JSON Schemas, error codes, constants, and configuration shared by every crate.
//!
//! Specification: Dokumentasi.md section 5 and section 6.1. Work lane: lane:core. Built by CM-03.

pub mod config;
pub mod error;
pub mod types;
pub mod wire;

/// Version of the specification this workspace implements.
pub const SPEC_VERSION: &str = "v3";
