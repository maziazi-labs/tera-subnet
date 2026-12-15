---
title: Tiering, moving averages, weight vector, and champion reference
description: "The tier of a task, the moving average of every hotkey, the weight vector that is submitted, and the champion that the next round publishes."
---

# Tiering, moving averages, weight vector, and champion reference

This page documents per-tier ranking, exponential moving averages, submitted weight vectors, and champion updates implemented in `crates/tera-scoring/src/tiers.rs` (CM-11, `Dokumentasi.md` sections 7.6 and 7.7).

## Three task tiers

Phase 1 benchmark tasks belong to three tiers with equal weight `TIER_WEIGHT = 1/3`:

| Tier | Phase 1 tasks | Focus |
| --- | --- | --- |
| `analytical` | `tpch_q09_profit_measure`, `tpch_q18_large_volume` | Multi-table analytical aggregation, semi-joins, covering indexes |
| `join_order` | `job_17a_multi_join` | Skewed multi-way join ordering and CTE materialization |
| `index_tuning` | `oss_supabase_audit_filter`, `oss_django_orm_pagination` | Non-SARGable predicates, JSONB filtering, deep pagination |

Each round evaluates one task (`TASK_ORDER[round_id % 5]`) and updates only that task's tier EMA; the other two tiers remain unchanged until their next round.

## Power-normalized Top-K tier weights (`tier_weights`)

1. Filter to eligible hotkeys whose post-dedup score satisfies `E_i > THETA` (`0.05`). If no hotkey is eligible, skip the tier update and log `NO_ELIGIBLE`.
2. Sort eligible hotkeys by descending `E_i` (ties broken lexicographically by hotkey) and keep the top `K` entries, where:
   ```text
   K = max(1, (15 * n_miners + 99) / 100)
   ```
   Integer arithmetic avoids floating-point rounding drift across platforms.
3. Compute power-normalized weights with `GAMMA = 2.0` via `libm::pow`:
   ```text
   w_i = E_i^2 / sum_j(E_j^2)
   ```

## Hotkey-keyed exponential moving average (`ema_update` and `combine_tiers`)

- Every hotkey evaluated in the round (`touched`) updates its tier EMA with `ETA = 0.2`:
  ```text
  W[tier][hotkey] = (1 - 0.2) * prev + 0.2 * w_i
  ```
  Evaluated hotkeys outside the top `K` (or failing the gate) receive `w_i = 0.0` and decay smoothly.
- Maps are keyed strictly by SS58 **hotkey**, never by UID. When a UID is deregistered and reassigned to a new hotkey, the new hotkey starts at `0.0` and inherits no historical EMA.
- Final combined weight across tiers is `W_i = sum_t (1/3 * W[t][i])`.

## Submitted weight vector (`weight_vector`)

1. Keep hotkeys with `W_i >= W_FLOOR` (`1e-3`), sorted by descending weight, capped at `MAX_WEIGHT_ENTRIES = 64`.
2. If fewer than on-chain `min_allowed_weights` entries clear `W_FLOOR`, backfill from the next largest positive weights (`W_i > 0.0`) up to `min(min_allowed_weights, 64)`.
3. Normalize kept entries to sum to `1.0`. If the vector is still empty or shorter than `min_allowed_weights`, the validator skips `set_weights` for that round and logs it.

Operational note for small subnets (`n_miners <= 6`, including the 3-miner testnet soak): `K` evaluates to `1`, so during early rounds only one hotkey may hold positive EMA. On the Bittensor testnet (`test`), the subnet owner must verify or set `min_allowed_weights = 1` at registration (`#28`) so `SetWeights` succeeds from Round 1.

## Anchor baseline with champion reference (`next_champion`)

- The scoring baseline is always the fixed task anchor (`R0`, `C0`, `L0`).
- Separately, each task tracks its best verified candidate so far as a **champion reference** (`Champion`), with a copy-filtering rule (`dedup.md`) that zeroes copies (`D = 0`) until a plateau occurs.
- At the end of a task round, the best candidate with `gate_ok == true`, `verified == true` (passes the 4 hidden verify parameter sets), and not a champion copy replaces the current champion if and only if it reduces `r_current_now` (the champion re-measured on the current round's parameter sets, or `R0` when no champion exists) by at least the `0.02` minimum gain threshold (`(r_current_now - R_new) / r_current_now >= 0.02`).
- Otherwise `rounds_unchanged` increments by `1`. Once `rounds_unchanged >= PLATEAU_TASK_ROUNDS` (`6`), `plateau_active` turns `true` so copy-zeroing relaxes until a new champion improves by at least `0.02`.
- Operator requirement: validator storage (`PGFIN_STORE_DIR`) holds `champions/<task_id>.json` and `ema.json` and must be mounted on persistent storage across restarts to maintain consensus alignment with other validators.

## Future evolution (`SCORING_VERSION` v6 and Phase 2+)

In post-MVP iterations, small-N bootstrapping can raise the `K` floor to `max(3, ceil(0.15 * n))`, plateau timing can align directly to chain `round_id` intervals to eliminate local restart drift, and Bittensor SDK v11 sub-mechanisms (`mechid`) allow assigning dedicated weight channels to PostgreSQL FinOps (`mechid = 0`), Python 3.12 FinOps (`mechid = 1`), and Rust/`PyO3` FinOps (`mechid = 2`).
