# tera-core

Wire types, JSON Schemas, error codes, constants, and configuration shared by every crate.

- Specification: Dokumentasi.md section 5 and section 6.1.
- Work lane: `lane:core`.
- Status: built by CM-03. It holds the wire types (`src/wire.rs`), the error codes
  (`src/error.rs`), the constants of the round and the limits of the miner service
  (`src/config.rs`), and the types of section 6.1 (`src/types.rs`).
- The JSON Schemas of the wire types are generated with `cargo xtask gen-schema` and committed
  to `docs/reference/wire.schema.json`.
