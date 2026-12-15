---
title: Deduplication and Sybil resistance
description: "The clusters of the answers of a round and the factor that keeps one operator from taking the weight of many hotkeys."
---

# Deduplication and Sybil resistance

This page documents round deduplication implemented in `crates/tera-scoring/src/dedup.rs` (CM-10, `Dokumentasi.md` section 7.5).

## Purpose

Without deduplication, a single operator can register `N` hotkeys and submit the exact same rewritten SQL or index set `N` times to multiply emission share, or clone the published champion solution with zero optimization effort. Deduplication assigns each scored candidate a factor `D` in `[0, 1]` and produces the post-dedup score `E = I * D`.

## Steps

Given the scored entries of one task round, the current task champion reference (if any), whether the plateau rule is active, and the post-deadline `RESULT_SEED`:

1. **Champion copy filter:** Unless `plateau_active` is `true`, any entry whose `canonical_hash` or `plan_shape_hash` matches the current champion receives `D = 0.0`, `E = 0.0`, and does not join any cluster.
2. **Gate filter:** Only entries with `gate_ok == true` (`G = 1`) and not filtered in Step 1 join clustering. Failed entries remain at `D = 0.0`.
3. **Union-find clustering:** Participating entries are grouped into connected components where an undirected edge connects two entries if they share any of:
   - the same `canonical_hash` (normalized `pg_query` AST + sorted `IndexSpec` hash, catching whitespace/alias/comment/commutative-operand copies),
   - the same `plan_shape_hash` (structural `EXPLAIN` plan-tree hash, catching syntactically different SQL that yields the identical execution plan), or
   - the same Bittensor `coldkey` (grouping multiple hotkeys owned by one operator).
4. **Deterministic post-deadline lottery order:** Inside each cluster, members are ordered by ascending 16-byte `blake2b-128(result_seed || hotkey_public_key_32_bytes)` digest, breaking any tie by SS58 hotkey string. Because `RESULT_SEED` is derived from the finalized block hash at `deadline_block` (after all miner answers have been collected), no miner can grind hotkeys or predict its rank in advance, and every honest validator computes the identical order.
5. **Harmonic decay factor:**
   - Rank `1` receives `D = 1.0`.
   - Rank `r > 1` receives `D = DUP_BASE / r = 0.1 / r`.

## Sybil bound

For `n` identical submissions (or `n` hotkeys under one coldkey), the sum of `D` across the cluster is:

```text
sum(D) = 1.0 + 0.1 * sum_{r=2..n} (1 / r)
```

For `n = 10`, total `D` is `1.192897` (at most 19.3% above a single hotkey before weight normalization). Because tier eligibility requires `E > THETA = 0.05` and every rank `r >= 2` has `D <= 0.05` while `I <= 1.0`, rank `r >= 2` duplicates do not clear the eligibility floor in Phase 1.

## Recorded trade-offs (R-13) and v6 roadmap

- **Deterministic lottery vs. arrival time:** Arrival timestamps differ across validators due to network latency and would break consensus (`vtrust`). Using a finalized post-deadline block hash keeps cluster ordering identical across validators.
- **Transitive coldkey edges:** In Phase 1 (owner decision D12), coldkey edges share the same union-find graph as hash edges, which means one coldkey submitting across two distinct plan shapes merges them into a single component (`test s4_f`). `SCORING_VERSION` v6 plans two-stage deduplication (cluster first by solution hashes, then decay per coldkey independently) to prevent intentional cross-cluster bridging while preserving the `1.192897` Sybil bound.
