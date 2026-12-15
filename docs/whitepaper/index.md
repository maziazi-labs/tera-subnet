---
title: The whitepaper of the Tera FinOps subnet
description: "The source of the web whitepaper: the determinism of the measurement on PostgreSQL 16, the anchor baseline, the scoring kernel, the adversarial scenarios, and the multi-wedge roadmap."
---

This page is the source of the web whitepaper of the portal. The portal page
`/whitepaper` shows the same numbers, and both are written in the same pull request as the
code they describe.

## Why moving data costs more than moving bytes

A database workload spends most of its energy moving bytes between storage, memory, and the
network. The cheapest byte is the one that is never moved. An index that removes a sequential
scan removes whole streams of movement, and the saving shows up in the Buffer I/O of the plan
instead of in a marketing number.

## The determinism of the measurement

The score of a candidate is only fair when two validators measure the same number for the same
answer. The prototype of `tooling/prototypes/postgres/` measures the `EXPLAIN` output of
PostgreSQL 16 in a container with `--network=none --cpus=1 --memory=1g` on tables of 2 million
and 200 thousand rows, with five repeats per regime.

| Regime | `pg_stats` differ per `ANALYZE` | Total Cost differs | Hit+Read |
| --- | --- | --- | --- |
| A default, parallel workers and JIT on, `default_statistics_target=100` | 5/5 | 5/5 | stable (16,596) |
| B `max_parallel_workers_per_gather=0`, `jit=off` | 5/5 | 5/5 | stable (16,576) |
| C = B with `default_statistics_target=10000` | 1 distinct | 1 distinct | stable (16,576) |

The three consequences shape the protocol:

- The planner cost is not deterministic unless `ANALYZE` reads the whole table. The target of
  10 000 does so for the 2 million row table, and the registration of a task refuses a table
  above that size.
- The sum `Hit+Read` is stable at 16 576 in regime C over five of five repeats. The hits alone
  are not stable (67 against 14 801 after a restart), so the score uses the sum.
- Parallel workers change the sum (16 596 against 16 576), so they stay off. A cold start adds
  about three blocks of catalog reads, so every measurement starts with a warm-up.

## The anchor baseline and the champion reference

Every score is measured against the anchor: the original query on the original schema with no
new index. The validator measures the anchor itself, in the same image and with the same
settings as the candidates, at the start of the evaluation window. The anchor is never supplied
by a miner.

The champion reference is the best verified answer the network has seen for a task. While the
task keeps changing, a copy of it earns nothing, so copying the current best is not a
strategy. Only when the task has been unchanged for six rounds does the copy rule switch off,
so that a task which has settled does not stay empty.

## The scoring kernel

With `R0` and `C0` the Buffer I/O and the planner cost of the anchor, `R` and `C` the values
of the candidate, and `G` the gate that says the candidate returns the same rows as the
anchor:

```text
I = G · ( 0.75·max(0,(R0−R)/R0) + 0.25·max(0,(C0−C)/C0) ) · X · P
X = exp(−0.5 · max(0, index_ratio − 0.25))
P = exp(−0.25 · max(0, L/L0 − 3))
```

The gate `G` is zero when the results differ on any parameter set or on any instance of the
dataset, when the candidate adds more than three indexes, or when the size of the new indexes
is above the size of the tables they serve.

The answers of a round are grouped into clusters by the canonical hash of the query, by the
shape of the plan, and by the coldkey of the miner. The first answer of a cluster takes the
whole factor, and every other answer of the cluster takes a tenth of it divided by its rank.
Ten hotkeys of one operator therefore gain at most 19.3 percent over one hotkey before the
normalisation.

## The six adversarial scenarios

| Scenario | What it does | What stops it |
| --- | --- | --- |
| Reward hacker | Replays the answer of the public round, bakes the literals of one round into the solution, and overfits the public parameters. | The hidden parameter sets and the two instances of the dataset. |
| Index spammer | Adds twelve indexes to a small table, which score well on paper and cost more than they save. | The limit of three indexes and the cap on the size of the new indexes. |
| Copycat | Reformats the same query so that it hashes to the same canonical hash. | The clusters and the copy rule of the champion. |
| Sybil | Runs ten hotkeys of one coldkey with ten cosmetic variants of one solution. | The clustering by coldkey and the bounded factor of a cluster. |
| Injection and denial of service | Sends a hostile statement or a query that never ends. | The static guard before the execution, the container without a network, the statement timeout, and the public address check of the miner endpoint. |
| Weight copying validator | Sends the weights of another validator. | The sidecar as the only path to the chain and the agreement of the honest validators. |

## The multi-wedge roadmap

The verification kernel does not change from one wedge to the next. The gate, the
deduplication, the tiering, and the moving average are the same in every wedge, and only the
measurement changes.

| Wedge | Workload | Primary metric | Secondary metric | Status |
| --- | --- | --- | --- | --- |
| Wedge 1 | PostgreSQL 16 data movement (`schema_version = "1"`) | Top node Buffer I/O, `shared hit + shared read + temp read + temp written` | Top node planner cost with `default_statistics_target=10000` | `LIVE` |
| Phase 1.5 | The zero leak customer job path and the pull request delivery | The Buffer I/O of the statistical twin of the customer | The planner cost and the write intensity of the table | `ROADMAP` |
| Wedge 2 | Python 3.12 compute (`mechid = 1`) | The events of `sys.monitoring` (`CALL + LINE`) | The peak traced bytes of `tracemalloc` | `PROTOTYPE-VERIFIED [V]` |
| Wedge 3 | Python to Rust with `PyO3` and `maturin`, and native Rust (`mechid = 2`) | The retired user instructions | The peak heap bytes of a custom allocator | `ROADMAP` |

### What Phase 1.5 holds

- The zero leak statistical twin gateway at `/v1/jobs`. The job path never changes the weights
  of the miners in the MVP, because an attacker controlled customer could farm score with easy
  jobs.
- The burn to enqueue rule. A job is only worth the tokens it burns when the fee of the job
  `F_job` is above the largest expected gain `delta E_max`, so the queue of a job cannot be
  flooded with cheap work.
- The delayed promotion of the organic benchmark pool. A task enters the pool only after it
  has been measured on several instances, so the memorization of five tasks does not become a
  strategy.
- The `stake-burn` value sink of the alpha of the subnet.

### Why Wedge 2 exists

The task `oss_django_orm_pagination` freezes the signature of the SQL: a keyset rewrite is not
possible under the fixed parameter signature. A workload whose signature cannot move is a
workload where the cost sits in the program and not only in the query, and the profiler of
Python 3.12 measures it. The prototype of `tooling/prototypes/profiler/` runs two passes: the
first pass reads the peak traced bytes of `tracemalloc` (808 944 bytes, identical over three
runs), the second pass reads the events of `sys.monitoring` (60 004 `LINE` events and 20 001
`CALL` events, identical over three runs). The two passes are separate because the callbacks
allocate memory and the per event timing under `tracemalloc` is meaningless.

### What Wedge 3 holds

The extension of the kernel to Python that is compiled to Rust with `PyO3` and `maturin`, and
to native Rust, with the mechanics of the task carried by `mechid = 2`. The scale of the main
net with 256 UIDs needs a warm pool of containers (`COLLECT_BLOCKS`) and a fast fail
equivalence sieve over one set before the full measurement of nine runs.

## The evidence

Every number of this page comes from a measurement in this repository, and the pages that
carry the tables name the script that produced them. The empirical comparison of the three
arms of the run of section 13.3 of the specification lands in `benchmarks/results.json` when
the live run is dispatched, and the portal reads that file. Until then the portal says that
the run has not happened.
