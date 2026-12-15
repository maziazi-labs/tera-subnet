---
title: The incentive mechanism
description: "How the answer of a miner is verified, how the measured saving becomes a score, and how the scores become the weights of the subnet."
---

# The incentive mechanism

The pages of the incentive mechanism of `tera-subnet`: how miner output is verified deterministically, how measured resource reduction becomes a score, how Sybil copies are deduplicated, and how scores become on-chain Bittensor weights.

| Page | Content | Implemented by |
| --- | --- | --- |
| `scoring.md` | The equivalence gate, hardware-independent resource metrics, index and AST bloat penalties, raw score, and design alternatives. | CM-09 (`score.rs`) |
| `dedup.md` | Champion copy filtering, canonical/plan-shape/coldkey union-find clusters, and post-deadline finalized-block lottery ordering. | CM-10 (`dedup.rs`) |
| `tiers-and-champion.md` | Three-tier Top-15% power-normalized weighting, hotkey-keyed exponential moving average, submitted weight vector, and anchor baseline with champion reference. | CM-11 (`tiers.rs`) |

## Workload-agnostic kernel

The Rust crate `crates/tera-scoring` is pure and deterministic: it computes `exp` and `pow` exclusively through `libm` and takes normalized primary (`R`) and secondary (`C`) measurements, footprint ratios (`X`), AST bloat ratios (`P`), and canonical/shape hashes.

- **Phase 1 (Live MVP, `schema_version = "1"`):** PostgreSQL 16 data-movement FinOps where `R` is top-node Buffer I/O (`shared_hit + shared_read + temp_read + temp_written`) and `C` is deterministic planner cost.
- **Phase 2 (Prototype-verified profiler, `mechid = 1`):** Python 3.12 compute FinOps where `R` is Pass-2 `sys.monitoring` (`CALL + LINE`) bytecode event count and `C` is Pass-1 `tracemalloc` peak traced heap bytes (`tooling/prototypes/profiler/`).
- **Phase 3 (Roadmap, `mechid = 2`):** Cross-language Python-to-Rust (`PyO3`/`maturin`) and native Rust compute FinOps using deterministic retired instruction counts and peak heap allocation bytes.

The full normative specification is section 7 of `Dokumentasi.md`, and golden reference vectors live in `tests/golden/scoring_golden.json`. Every change to consensus scoring paths in `crates/tera-scoring` raises `SCORING_VERSION` (coupled to on-chain `weights_version`) and updates these pages in the same pull request (rules V-7 and V-10).
