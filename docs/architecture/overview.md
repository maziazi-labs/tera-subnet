---
title: The architecture of the Tera FinOps subnet
description: "The validator, the miner, the sidecar, the sandbox, and the verification kernel that every wedge of the roadmap shares."
---

The subnet has four processes and one kernel. The kernel is written once, in pure Rust, and every
wedge of the roadmap measures a different workload with it.

## The parts

| Part | Crate or folder | What it does |
| --- | --- | --- |
| The wire types | `crates/tera-core` | The types that travel between the miner and the validator, the error codes, the constants, and the JSON Schemas of the wire. |
| The SQL guard | `crates/tera-sql` | The `pg_query` AST guard, the index rules, the parameter renderer, the canonical SQL hash, and the plan shape hash. |
| The scoring kernel | `crates/tera-scoring` | The raw score, the deduplication, the tiering, the moving average, the weight vector, and the champion reference. |
| The tasks | `crates/tera-tasks` | The task specs in TOML, the deterministic sampler of the parameters, and the lock file. |
| The sandbox | `crates/tera-sandbox` | The recipe of the image, the runner of the container, the executors, and the measurement. |
| The validator | `crates/tera-validator` | The round, the client of the miners, the evaluator, and the setter of the weights. |
| The miner | `crates/tera-miner` | The service that answers a task, the cache of the answers, and the solver strategies. |
| The command line | `crates/tera-cli` | The `tera-finops` binary: the scrubber, the linter, the locker of a task, and the harness of the empirical run. |
| The sidecar | `sidecar/` and `crates/tera-sidecar-client` | The Python 3.12 process on the Bittensor SDK v11 that owns the wallet, with five commands over a Unix socket. |

## The path of one answer

1. The validator draws the parameters of a round from the sampler and freezes them at a block.
2. The miner receives the anonymised task and returns a rewrite and at most three index
   specifications.
3. The validator checks the answer with the AST guard before it runs anything. A candidate that
   changes the semantics never reaches the container.
4. The sandbox measures the candidate and the anchor in the same image, with the same settings,
   and with a warm-up before the measured run.
5. The scoring kernel turns the measurement into a score, and the deduplication groups the answers
   of the round into clusters.
6. The validator submits the weight vector through the sidecar, and the sidecar is the only path
   from a validator to the chain.

## The sidecar

The validator never holds a wallet. The sidecar is a Python 3.12 process that talks to the
Bittensor SDK v11 and speaks five commands over a Unix socket: the handshake, the registration of
a hotkey, the commitment of the weights, the reveal of the weights, and the query of the state.
The Rust client spawns the process and supervises it.

The split keeps the wallet in the language that the SDK supports and keeps the measurement in the
language that is deterministic. The socket is the only path to the chain, so a validator that
tries to copy the weights of another validator has no way to reach the chain at all.

## The sandbox

The container has no network, a read-only role, a statement timeout, and a fixed set of planner
settings. The determinism of the measurement depends on those settings, and the measurements of
`tooling/prototypes/postgres/` found which ones matter:

- `default_statistics_target = 10000`, so that `ANALYZE` reads the whole table and the planner cost
  stops depending on the sample.
- `max_parallel_workers_per_gather = 0`, because the parallel workers change the sum of the Buffer
  I/O.
- `jit = off`, for the same reason.

## The verification kernel

The kernel of `crates/tera-scoring` is pure and takes normalized measurements. It computes `exp`
and `pow` through `libm` only, so that the same input gives the same output on every machine.

- The gate `G` says that the candidate returns the same rows as the anchor.
- The raw score `I` weighs the primary metric at 75 percent and the secondary metric at 25 percent.
- The footprint factor `X` and the bloat factor `P` bound the value of an index.
- The deduplication clusters the answers by the canonical hash, the plan shape, and the coldkey.
- The tiering keeps the top 15 percent of the miners in a tier, with a power-normalized weight.
- The moving average smooths the weight of a hotkey over the rounds, with `ETA = 0.2`.
- The champion reference is the best verified answer, and a copy of it earns nothing while the task
  keeps changing.

Every change of a consensus path raises `SCORING_VERSION`, and the golden vectors of
`tests/golden/scoring_golden.json` and the pages of `docs/incentive-mechanism/` change in the
same pull request.

## The wedges

The kernel does not change from one wedge to the next. Only the measurement does.

| Wedge | Workload | Measurement | Status |
| --- | --- | --- | --- |
| Wedge 1 | PostgreSQL 16 data movement (`schema_version = "1"`) | Top node Buffer I/O and top node planner cost | `LIVE` |
| Phase 1.5 | The zero leak customer job path and the pull request delivery | The Buffer I/O of the statistical twin | `ROADMAP` |
| Wedge 2 | Python 3.12 compute (`mechid = 1`) | The events of `sys.monitoring` and the peak of `tracemalloc` | `PROTOTYPE-VERIFIED [V]` |
| Wedge 3 | Python to Rust with `PyO3` and `maturin`, and native Rust (`mechid = 2`) | The retired user instructions and the peak heap bytes | `ROADMAP` |

The [whitepaper](../whitepaper/index.md) carries the details of every wedge and of the six
adversarial scenarios that the design answers.
