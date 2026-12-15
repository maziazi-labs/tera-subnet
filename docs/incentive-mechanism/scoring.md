---
title: The raw score
description: "The gate, the two penalties, and the raw score of one candidate of the scoring kernel."
---

# The raw score

This page documents the gate, the two penalties, and the raw score of one candidate implemented in `crates/tera-scoring/src/score.rs` (CM-09). Deduplication is in `dedup.md`, and tiering, moving averages, weight vectors, and the champion reference are in `tiers-and-champion.md`.

## The anchor

Every candidate is measured against the fixed anchor of the task: the original query on the original schema with no new indexes. The validator measures the anchor itself in the same image and with the same settings as the candidates at the start of the evaluation window. The anchor never comes from a miner and never moves across rounds, preventing score erosion.

| Name | Meaning |
| --- | --- |
| `R0` | Top-node Buffer I/O of the anchor (`shared_hit + shared_read + temp_read + temp_written`). |
| `C0` | Top-node planner cost of the anchor (`default_statistics_target = 10000`). |
| `L0` | SQL parse-tree (AST) node count of the anchor query from `pg_query`. |

## The candidate

| Name | Meaning |
| --- | --- |
| `R` | Top-node Buffer I/O of the candidate. |
| `C` | Top-node planner cost of the candidate. |
| `L` | SQL parse-tree (AST) node count of the candidate query from `pg_query`. |
| `index_ratio` | Total size of new indexes divided by the size of the tables that received a new index. |

The buffer count and planner cost are medians over the three measured parameter sets. Top-node buffer counts from `EXPLAIN (ANALYZE, BUFFERS, TIMING OFF, FORMAT JSON)` include child nodes, and planning buffers are excluded. When a candidate adds no index, `index_ratio` is `0.0`.

## The gate

The gate `G` is `1` or `0`. It is `1` only when all of the following hold:

1. The static `pg_query` AST guard and index rules pass (at most 3 new indexes).
2. The Rust maintainability gate passes.
3. Exact row results match the anchor on every public and post-deadline hidden parameter set across both dataset instances (`main` and `alt`).
4. No statement times out or fails, and repeated measurements stay within `STABILITY_TOL` (`0.005`).
5. `index_ratio <= 1.0`.

Any failure closes the gate (`G = 0`) with its explicit reject reason, yielding a score of `0`.

## The penalties

Two exponential penalties discourage buying I/O reduction through excessive storage overhead or bloated SQL rewrites:

```text
X = exp(-0.5 * max(0, index_ratio - 0.25))
P = exp(-0.25 * max(0, L / L0 - 3.0))
```

- `X` stays `1.0` while new indexes remain at or below 25% of the touched base tables, then decays with rate `0.5` above `0.25`.
- `P` stays `1.0` while the candidate SQL parse-tree node count `L` remains at or below 3x the anchor AST node count `L0`, then decays with rate `0.25` above `3.0`.

## The raw score

```text
I = G * (0.75 * max(0, (R0 - R) / R0) + 0.25 * max(0, (C0 - C) / C0)) * X * P
```

The improvement blends Buffer I/O reduction at weight `0.75` and planner cost reduction at weight `0.25`. Regression on either term clamps at `0.0` (never negative). The raw score lies in `[0, 1]` and is monotone non-increasing in `R`, `C`, `index_ratio`, and `L`.

## The hard cap and residual trade-off (R-14)

A candidate with `index_ratio > 1.0` closes the gate with `INDEX_SIZE_HARD_CAP` and scores `0`. Between `0.25` and `1.0`, the soft penalty `X` applies: golden case G (`index_ratio = 1.0`) scores `0.549831`, which can still exceed a compact rewrite with a smaller I/O cut (case D scores `0.5`). The three-index limit bounds this region in Phase 1; Phase 1.5 and `SCORING_VERSION` v6 plan workload write-intensity weighting from `pg_stat_user_tables` and a steeper `X_K` decay.

## The constants

| Constant | Value | Meaning |
| --- | --- | --- |
| `W_R` | `0.75` | Weight of Buffer I/O reduction. |
| `W_C` | `0.25` | Weight of planner cost reduction. |
| `X_K` | `0.5` | Decay rate of the index-size penalty above `X_THRESHOLD`. |
| `X_THRESHOLD` | `0.25` | Free index-ratio allowance where `X = 1.0`. |
| `INDEX_RATIO_HARD` | `1.0` | Hard gate cap above which `G = 0` (`INDEX_SIZE_HARD_CAP`). |
| `P_K` | `0.25` | Decay rate of the SQL AST bloat penalty above `P_THRESHOLD`. |
| `P_THRESHOLD` | `3.0` | Free AST-size ratio `L / L0` where `P = 1.0`. |
| `MIN_R0` | `5000` | Minimum anchor Buffer I/O required for task registration. |

## Alternatives considered

- **Wall-clock latency (rejected):** varies across validator CPU models, thermal throttling, and host page caches, breaking Bittensor validator consensus (`vtrust`). Top-node PostgreSQL 16 Buffer I/O (`shared_hit + shared_read + temp_read + temp_written`) with `jit = off`, `max_parallel_workers_per_gather = 0`, and baked `default_statistics_target = 10000` is invariant across repeated runs (`Dokumentasi.md` section 9.7).
- **Planner cost alone (rejected):** depends purely on catalog statistics and can be gamed without reducing actual page reads.
- **Moving baseline (rejected):** replacing the anchor baseline with the previous winner shrinks scores toward zero as tasks converge and desynchronizes validators with different local histories. `tera-subnet` keeps a fixed anchor baseline and publishes the champion only as a copy-filtering reference (`tiers-and-champion.md`).

## Version coupling and platform determinism

`SCORING_VERSION` in `crates/tera-scoring/src/constants.rs` is `5` and matches `tests/golden/scoring_golden.json`. CM-09 raised it to two with the gate, the penalties, and the raw score, CM-15 raised it to three with the sandbox (`crates/tera-sandbox`), whose measurement of the buffers and of the plan of a candidate is a path of the consensus under rule V-7 of section 12.7, CM-17 raised it to four with the canonical hash of a query, which erases the location of every nested message of the parse tree, so that the hash of a query no longer follows the whitespace of its nested parts, and CM-16 raised it to five with the evaluator of the validator (`crates/tera-validator/src/evaluator.rs`), whose order of the fast failure and whose attribution of a failure are a path of the consensus as well. The validator passes `SCORING_VERSION` as `version_key` to `SetWeights`, and the subnet owner sets the on-chain hyperparameter `weights_version` to the same integer on the Bittensor testnet (`test`). All `exp` and `pow` operations call `libm` exclusively so every host produces identical weights within the golden tolerance (`1e-6`).
