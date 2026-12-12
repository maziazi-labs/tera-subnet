# tera-subnet

A Bittensor subnet that scores PostgreSQL query optimisations. Miners submit a rewritten query and up to three index specifications for a fixed task. Validators run every candidate in a disposable PostgreSQL 16 container and score it on buffer reads, planner cost, plan stability, index size, bloat, and originality. Weights come from a pure, deterministic scoring engine written in Rust.

Status: scaffold. The specification is final (`Dokumentasi.md`, v3 with the review of 2026-12-12 applied); the crates are stubs; no subnet is registered and no release exists.

## Read this first

| File | What it is |
| --- | --- |
| `Dokumentasi.md` | The technical specification. Every contract, number, and decision lives here. |
| `CONTRIBUTING.md` | Rules for people and agents: pull requests, protected paths, versions, languages, writing. CI enforces them. |
| `docs/EXECUTION.md` | The work plan: lanes, waves, what blocks what, and which issue to pick next. |
| `docs/FINDINGS.md` | Dated findings about CI/CD, the Bittensor SDK, the sandbox, and the toolchain. |
| `SECURITY.md` | How to report a vulnerability and what never goes into an issue. |
| `LICENSE` | Apache-2.0. |

## Repository map

```
crates/               Rust workspace
  tera-core/            wire types, JSON Schemas, error codes, constants, config
  tera-sql/             guard, index rules, canonical hash, plan-shape hash, gate, anonymizer
  tera-scoring/         pure scoring engine: formula, dedup, tiering, EMA, champion
  tera-tasks/           task specs (TOML), parameter sampling, lock file
  tera-sandbox/         image recipe helpers, container runner, executors, measurement
  tera-sidecar-client/  spawns and supervises the Python sidecar
  tera-validator/       binary: round runner, evaluator, miner client, store
  tera-miner/           binary: axum service, answer cache, strategies
  tera-cli/             binary `tera-finops`: anonymize, deanonymize, lock-task, lint-sql
  tera-spec-tests/      test-only crate: protected spec tests, fakes, the pending macro
xtask/                `cargo xtask`: no-manual-version, language-boundary, release-check, protect-tests, gen-schema
sidecar/              Python 3.12 process that calls the Bittensor SDK (five commands)
web/                  Astro + Starlight portal (TypeScript)
packages/             distribution recipes: sidecar wheel, release tarball assembly
deploy/               sandbox image template, postgresql.conf, dataset builders, testnet notes
benchmarks/           results.json, network.json, raw empirical runs
docs/                 public documentation source, EXECUTION.md, FINDINGS.md
tests/                protected fixtures (golden/), SQL fixtures, pending.toml
tooling/prototypes/   frozen Python evidence from the specification phase; never imported
```

## Local loop

Requirements: Rust 1.99.0 (pinned in `rust-toolchain.toml`, installed by rustup), `cargo-nextest`, `cargo-deny`, Docker for the integration tests, Python 3.12 for `sidecar/`, Node 22 for `web/`.

```bash
make hooks     # once per clone: installs the pre-push hook
make verify    # fmt, clippy, deny, tests, and the xtask checks
```

## Work

Work is tracked in GitHub issues, one per commit of the plan in `Dokumentasi.md` section 12.5. Pick an issue labeled `status:ready`, make its acceptance command pass, and paste the output in the pull request. `docs/EXECUTION.md` shows which issues can run in parallel and which block others.

## Evidence

The evidence table (measured results per task) is added by the last documentation commit, when `benchmarks/results.json` exists. Until then this section is empty on purpose: no number in this repository is quoted before it is measured.
