# tera-sql

SQL guard, index rules, parameter renderer, canonical hash, plan-shape hash, maintainability gate, and anonymizer.

- Specification: `Dokumentasi.md` section 6.3, section 8.6, and section 9.
- Work lane: `lane:sql`.
- Status (`v0.2.0`):
  - **Built (CM-12, #50):** `pg_query` AST query guard (`src/guard.rs`), index rules and DDL renderer (`src/index.rs`), AST parameter binder (`src/render.rs`), AST walker (`src/tree.rs`), and shared types (`src/types.rs`).
  - **Built (CM-13, #68):** canonical SQL hash and execution plan-shape hash (`src/hash.rs`).
  - **Remaining:** maintainability gate (`src/gate.rs`, `#18`), local SQL anonymizer (`src/anonymize.rs`, `#17`), and security/correctness fixes for `IndexSpec.include` validation/quoting and 64-bit `Int8` rendering (`docs/FINDINGS.md`, `#15`).
