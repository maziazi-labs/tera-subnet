# tera-subnet

A verifiable cloud and compute FinOps protocol on Bittensor, launching with **PostgreSQL 16 query and index optimization** as its first deterministic workload wedge.

Managed databases dominate cloud infrastructure bills through over-provisioned storage IOPS and memory. Existing free advisors recommend indexes without rewriting queries, while one-shot LLM rewrites frequently alter query semantics. `tera-subnet` pairs open miner competition with a deterministic, hardware-independent Rust verification engine:

1. Miners receive a parameterized workload and return **(a) an equivalence-preserving query rewrite** and **(b) up to three index specifications**.
2. Validators run every candidate inside a disposable, networkless container sandbox, reject any candidate whose output differs on hidden post-deadline parameter draws across dual dataset seeds (`main` and `alt`), and measure hardware-independent resource cost.
3. Weights come from a pure, deterministic Rust scoring kernel (`libm`-only floating point, AST/plan-shape/coldkey Sybil deduplication, power-normalized hotkey-keyed moving averages) coupled to the chain's `weights_version` through a minimal five-command Python sidecar on Bittensor SDK v11.

The result is **equivalence-tested SQL rewrites with safe index synthesis**: the rewrite is only counted when it returns the same rows as the anchor on the hidden parameter sets and on the two instances of the workload, and the index is only counted when it stays under three indexes and under the size of the tables it serves.

| | |
| --- | --- |
| The portal | <https://tera-finops-portal.maziazi.workers.dev> (Cloudflare Workers, deployed by the `web-deploy` job) |
| The network | Bittensor testnet (`test`), netuid not registered yet (owner action `#28`) |
| The documentation | <https://tera-finops-portal.maziazi.workers.dev/docs/> and the `docs/` tree of this repository, which is the single source of truth |

## Status (`v0.2.0`)

`v0.1.0` and `v0.2.0` are tagged on `main`. Core wire contracts (`tera-core`), the five-command Bittensor SDK v11 sidecar (`sidecar/`, `tera-sidecar-client`), the pure Rust scoring engine (`tera-scoring`, `SCORING_VERSION = 5`), the `pg_query` AST guard, index rules, parameter renderer, canonical SQL hash, and plan-shape hash (`tera-sql`), the Astro + Starlight web portal scaffold and `/network` page (`web/`), and the validator/miner walking skeleton (`tera-validator`, `tera-miner`) are merged.

Active work toward `v0.3.0` through `v1.0.0`: task registry and deterministic sampler (`tera-tasks`, `#14`), disposable PostgreSQL 16 Docker sandbox (`tera-sandbox`, `#15`), full equivalence evaluator (`#16`), local SQL anonymizer and `tera-finops` CLI (`#17`), maintainability gate (`#18`), miner answer cache and diverse LLM solver strategies (`#19`), full multi-miner round runner and weight setter hardening (`#20`, `#21`), release packaging and live Bittensor testnet (`test`) soak (`#22`, `#28`, `#32`), and the three-arm empirical benchmark harness (`#23`).

## Architecture: One Verification Kernel, Multi-Wedge FinOps Roadmap

Phase 1 code stays strictly focused on PostgreSQL 16 SQL and index optimization (zero speculative multi-language abstractions in `v1` wire types). At the protocol level, `tera-scoring`, post-finality `RESULT_SEED` falsification, and ephemeral networkless sandboxes form a workload-agnostic FinOps verification kernel designed to expand across deterministic workload cartridges:

| Stage | Workload Wedge | Primary Metric (`R`, 75%) | Secondary Metric (`C`, 25%) | Equivalence & Safety Gates | Status |
| --- | --- | --- | --- | --- | --- |
| **Wedge 1 (`v1`)** | **PostgreSQL 16 Data-Movement FinOps** (`schema_version = "1"`) | Top-node Buffer I/O (`shared_hit + shared_read + temp_read + temp_written`) | Top-node planner cost (`default_statistics_target=10000`) | Exact row match on public + post-deadline hidden sets (`main`/`alt`), `pg_query` AST guard, `<= 3` indexes, `index_ratio <= 1.0`, plan bloat penalty | **`LIVE`** |
| **Phase 1.5 (Commercial Bridge)** | **Zero-Leak Customer `/v1/jobs` & FinOps PRs** | Synthesized `PGDATA` twin Buffer I/O | Planner cost + table write-intensity weight | Local `tera-finops anonymize` + safe stats sketch, Consensus-Weight-Gated routing, Burn-to-Enqueue anti-farming, `CREATE INDEX CONCURRENTLY` PR + `stake-burn` receipts | **`ROADMAP`** |
| **Wedge 2 (`mechid = 1`)** | **Python 3.12 Compute FinOps** (ORM call sites + data loops) | Pass-2 `sys.monitoring` (`CALL + LINE` deterministic bytecode events) | Pass-1 `tracemalloc` deterministic peak traced heap bytes | Exact output equivalence on hidden `RESULT_SEED` inputs, `--network=none` CPython sandbox, `ruff` + `radon` cyclomatic complexity `<= 10` | **`PROTOTYPE-VERIFIED [V]`** (`tooling/prototypes/profiler/`) |
| **Wedge 3 (`mechid = 2`)** | **Python-to-Rust (`PyO3`/`maturin`) & Native Rust FinOps** | Deterministic retired user instructions | Custom `GlobalAlloc` peak heap bytes | Exact FFI output/error equivalence, wheel bloat cap, `clippy` complexity cap, `#[forbid(unsafe_code)]` outside FFI shim | **`ROADMAP`** |

Wedge 2 exists because the task `oss_django_orm_pagination` freezes the signature of the SQL, so a
keyset rewrite is not possible under that signature and the cost of the workload sits in the
program instead of in the query. The profiler of Python 3.12 measures it: a peak of 808,944 traced
bytes and 60,004 line events with 20,001 call events, identical over three runs.

## Read this first

| File | What it is |
| --- | --- |
| `Dokumentasi.md` | The technical specification. Every contract, number, and decision lives here. |
| `CONTRIBUTING.md` | Rules for people and agents: pull requests, protected paths, versions, languages, writing. CI enforces them. |
| `docs/EXECUTION.md` | The live work plan after `v0.2.0`: parallel waves, lanes, file locks, and which issue to pick next. |
| `docs/TIMELINE.md` | The release train (`0.1.0` to `1.0.0`), parallel lane calendar, and owner actions. |
| `docs/SCALING_HOSTING.md` | Portable hosting plan: start on a local `arm64` laptop today and lift-and-shift to `$0` free-tier cloud VMs (OCI Always Free, Azure Free, AWS Free Plan, GCP Trial) and mainnet scale. |
| `docs/FINDINGS.md` | Dated empirical findings about CI/CD, the Bittensor SDK v11, the sandbox, and codebase audits. |
| `docs/incentive-mechanism/` | Public documentation of the raw score, Sybil deduplication, tiering, moving average, and champion reference. |
| `docs/whitepaper/` | The source of the whitepaper of the portal: the determinism of the measurement, the scoring kernel, the six adversarial scenarios, and the multi-wedge roadmap. |
| `docs/architecture/`, `docs/operators/`, `docs/getting-started/` | The parts of the system, the runbooks of the validator and of the miner on the Bittensor testnet (`test`), and the command line. |
| `SECURITY.md` | How to report a vulnerability and what never goes into an issue. |
| `LICENSE` | Apache-2.0. |

## Repository map

```
crates/               Rust workspace
  tera-core/            wire types, JSON Schemas, error codes, constants, config (built)
  tera-sql/             pg_query guard, index rules, renderer, canonical & plan hashes (built); gate & anonymizer (#17, #18)
  tera-scoring/         pure scoring engine: raw score, dedup, tiering, EMA, weight vector, champion (built)
  tera-tasks/           task specs (TOML), deterministic parameter sampling, lock file (#14)
  tera-sandbox/         image recipe helpers, container runner, executors, measurement (#15)
  tera-sidecar-client/  spawns and supervises the Python sidecar over UDS (built)
  tera-validator/       binary: skeleton round, miner client, weight setter (built); evaluator & full round (#16, #20, #21)
  tera-miner/           binary: axum service & echo strategy (built); cache & diverse LLM strategies (#19)
  tera-cli/             binary `tera-finops`: lock-task (#14), anonymize/deanonymize/lint-sql (#17), empirical (#23)
  tera-spec-tests/      test-only crate: protected spec tests, fakes, the pending macro (protected)
xtask/                `cargo xtask`: no-manual-version, language-boundary, release-check, protect-tests, gen-schema
sidecar/              Python 3.12 process calling Bittensor SDK v11 (five commands over UDS, built)
web/                  Astro + Starlight portal (TypeScript, `/` + `/network` scaffold built; `/benchmarks` & docs in #26, #24)
packages/             distribution recipes: sidecar wheel, release tarball assembly (#22)
deploy/               sandbox image template, postgresql.conf, dataset builders, testnet runbook (#15, #22)
benchmarks/           results.json (#23), network.json, pre-registered empirical runs
docs/                 public documentation source, EXECUTION.md, TIMELINE.md, FINDINGS.md, incentive-mechanism/
tests/                protected golden fixtures (golden/), SQL fixtures, pending.toml, protected.manifest
tooling/prototypes/   frozen Python evidence from the specification phase (including PG16 determinism & Phase 2 profiler)
```

## Local loop

Requirements: Rust 1.99.0 (pinned in `rust-toolchain.toml`, installed by rustup), `cargo-nextest`, `cargo-deny`, Docker for the integration tests, Python 3.12 with `uv` for `sidecar/`, Node 22 for `web/`.

```bash
make hooks     # once per clone: installs the local hooks
make verify    # fmt, clippy, deny, tests, and the xtask checks
```

## Work and parallel execution

Work is tracked in GitHub issues, one per commit of the plan in `Dokumentasi.md` section 12.5. Pick an issue labeled `status:ready`, run in an isolated `git worktree`, make its acceptance command pass, and paste the output in the pull request. `docs/EXECUTION.md` documents the post-`v0.2.0` parallel waves (up to five concurrent coding worktrees) and shared-file merge rules.

## Evidence

Every number below was measured in this repository. A number that no run has produced is never
printed here.

### The determinism of the measurement (measured)

The prototype of the PostgreSQL 16 sandbox measures the plan of the query in a container with no
network, one CPU, and one gigabyte of memory, on tables of two million and two hundred thousand
rows, with five repeats per regime.

| Regime | `pg_stats` differ per `ANALYZE` | Total Cost differs | Hit+Read |
| --- | --- | --- | --- |
| A default (parallel workers and JIT on, `default_statistics_target=100`) | 5/5 | 5/5 | stable (16,596) |
| B `max_parallel_workers_per_gather=0; jit=off` | 5/5 | 5/5 | stable (16,576) |
| C = B + `default_statistics_target=10000` | 1 distinct | 1 distinct | stable (16,576) |

The sum `Hit+Read` is stable at 16,576 in regime C over five of five repeats, while the hits alone
are not (67 against 14,801 after a restart), so the score uses the sum. The parallel workers change
the sum (16,596 against 16,576), so they stay off. A cold start adds about three blocks of catalog
reads, so every measurement starts with a warm-up.

### The profiler of Python 3.12 (measured)

The prototype of `tooling/prototypes/profiler/` runs two passes: the peak of the traced bytes of
`tracemalloc` is 808,944 bytes and identical over three runs, and the events of `sys.monitoring`
are 60,004 `LINE` events and 20,001 `CALL` events, also identical over three runs.

### The empirical comparison of the three arms (not measured yet)

The three-arm comparison (one-shot LLM against one agent with an `EXPLAIN` loop against
heterogeneous N-miner best-of-N at an equal budget) lands when `benchmarks/results.json` is
generated by `#23` (`CM-23`). The portal reads that file and shows the table the moment the run
writes it. Until then no unmeasured benchmark claim is printed here.

The netuid of the Bittensor testnet (`test`) lands with the owner action `#28`, and the snapshot
of the network lands in `benchmarks/network.json`.
