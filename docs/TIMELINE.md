# Timeline

The plan of `Dokumentasi.md` section 12.5 as a calendar: what has to be green on which day, which lanes run in parallel, and what only the owner can do. The dates are the targets of `release-gates.toml` and the calendar of `Dokumentasi.md` section 12.6. A slip and its reason go to `docs/FINDINGS.md`.

## The release train

| Version | Target | Status | Gate | What it means |
| --- | --- | --- | --- | --- |
| `0.1.0` | 2026-12-18 | Tagged 2026-12-13 (live check open in `#5`) | `scripts/check_testnet.sh --skeleton` | one signed round from validator to miner through two sidecars, one `set_weights` accepted on the Bittensor testnet (`test`) after owner action `#28` |
| `0.2.0` | 2026-12-22 | Tagged 2026-12-13 (3 `T-10` spec bodies cleared in `#21`) | `cargo nextest run -p tera-scoring -p tera-sql` | scoring engine (`raw_score`, `dedup`, `tiers`, `ema`, `weight_vector`, `next_champion`) and `pg_query` SQL guard + canonical/plan hashes are merged and green |
| `0.3.0` | 2026-12-31 | Next code milestone | `make verify-full` | `tera-tasks` (`#14`), `tera-sandbox` (`#15`), `evaluator` (`#16`), `tera-miner` strategies (`#19`), full `RoundRunner` (`#20`), and `WeightSetter` hardening (`#21`) are green with Docker integration tests and zero orphaned `T-09`..`T-21` pending entries |
| `0.4.0` | 2027-01-03 | Planned | `scripts/check_testnet.sh --soak` | release tarballs, wheel, GHCR images (`#22`), and ten real rounds across three distinct miners with revealed weights on the Bittensor testnet (`test`) |
| `1.0.0-rc.1` | 2027-01-08 | Planned | `cargo xtask sync-docs --check` | three-arm heterogeneous empirical `results.json` (`#23`), `/benchmarks` page (`#26`), unified Starlight `docs/`, FinOps multi-wedge whitepaper, README evidence table (`#24`), and deployed portal |
| `1.0.0` | 2027-01-11 | Planned | `make verify-full` | every row above verified on the release commit, `docs/FINDINGS.md` current, no pending entry left for any Must item |

## The calendar

| Date | Release and gate | What has to be green |
| --- | --- | --- |
| 2026-12-14 to 2026-12-18 | Complete live `0.1.0` gate (`#5`) & Wave A (`#78`, `#2`, `#14`, `#18`, `#19`, `#26`) | owner completes `#28` (register subnet on Bittensor testnet (`test`), run `start-call`, set `min_allowed_weights = 1` and `weights_version = 2`), `#29` (secrets), `#35` (confirm D6/D8/D23), and live `scripts/check_testnet.sh --skeleton`; Wave A coding worktrees land `#78`, `#2`, `#14`, `#18`, `#19`, and `#26` |
| 2026-12-19 to 2026-12-22 | Wave B (`#15`, `#17`) + Wave C (`#16`) & HackQuest Checkpoint #2 | `tera-sandbox` (`#15`, Docker PG16 + `Int8`/`include` security fixes), `tera-sql` anonymizer & `tera-finops` CLI (`#17`), and `evaluator` (`#16`) are merged; owner provisions the 3 miner VMs (with 2 GB swap) and an `x86_64` validator host (`#32`) before the Dec 23 organizer holiday |
| 2026-12-23 to 2026-12-31 | `0.3.0`, gate `make verify-full` (Waves D and E: `#20`, `#21`) | full multi-miner `RoundRunner`, persistent `PGFIN_STORE_DIR`, sidecar concurrency & reconnect fixes (`#20`), and `WeightSetter` hardening + clearing all remaining Must `pending.toml` lines (`#21`); Docker integration suite and a local multi-miner round are green |
| 2027-01-01 to 2027-01-03 | `0.4.0`, gate `scripts/check_testnet.sh --soak` (Wave F: `#22`) | release assets, sidecar wheel, GHCR images, x86_64 determinism check, and operator runbook (`#22`) are green; ten real rounds with three distinct coldkey/strategy miners end with revealed weights on Bittensor testnet (`test`) |
| 2027-01-04 to 2027-01-08 | `1.0.0-rc.1`, gate `cargo xtask sync-docs --check` (Waves G and H: `#23`, `#24`) | three-arm heterogeneous empirical harness writes `benchmarks/results.json` (`#23`), `/benchmarks` displays real numbers (`#26`), unified `docs/` + multi-wedge FinOps whitepaper + README evidence table ship (`#24`), and portal is live on Cloudflare Workers |
| 2027-01-09 to 2027-01-11 | `1.0.0`, gate `make verify-full` + owner `#34` | pitch deck draft and 3 to 5 minute demo video (`#34`, citing only measured `benchmarks/results.json` figures); `1.0.0` release verified |
| 2027-01-12 22:59 WIB | HackQuest submission closes | owner action `#36` submits repository, portal, video, deck, and live Bittensor testnet (`test`) netuid; keep subnet, miners, validator, and portal live until announcement on 2027-01-19 |

## The lanes that run in parallel

One issue per commit of the plan, one pull request per issue, one `git worktree` per issue. See `docs/EXECUTION.md` for the exact shared-file merge rules and wave table.

| Lane | Remaining issues in order | Primary files |
| --- | --- | --- |
| `lane:ops` | `#78`, `#2`, `#22` | `release-please-config.json`, `xtask/src/protect.rs`, `.github/workflows/pipeline.yml`, `packages/**`, `Dockerfile`, `deploy/testnet.md` |
| `lane:core` | `#14` | `crates/tera-tasks/**`, `tests/fixtures/sql/**` |
| `lane:sql` | `#18` (Wave A), `#17` (Wave B) | `crates/tera-sql/src/{gate.rs,anonymize.rs,lib.rs}`, `crates/tera-cli/**` |
| `lane:sandbox` | `#15` (Wave B), `#16` (Wave C) | `crates/tera-sandbox/**`, `deploy/sandbox/**`, `crates/tera-validator/src/evaluator.rs` |
| `lane:chain` | `#19` (Wave A), `#20` (Wave D), `#21` (Wave E) | `crates/tera-miner/**`, `crates/tera-validator/src/{round.rs,miner_client.rs,weights.rs}`, `sidecar/src/tera_sidecar/{server.py,chain.py}` |
| `lane:web` | `#26` (Wave A UI / Wave H data), `#24` (Wave H) | `web/src/**`, `docs/**`, `README.md`, `xtask/src/docs.rs` |
| `lane:evidence` | `#23` (Wave G), owner `#33`, `#34`, `#36` | `crates/tera-cli/**`, `benchmarks/**`, `.github/workflows/empirical.yml` |

## The owner lane

No agent can do these. They are the owner actions of `docs/EXECUTION.md`.

| Issue | Deadline | What it is |
| --- | --- | --- |
| `#28` | 2026-12-18 (urgent before Dec 23) | wallets (4 distinct coldkeys), subnet registration on Bittensor testnet (`test`), `start-call`, hyperparameters (`commit_reveal_weights_enabled = true`, `min_allowed_weights = 1`, `weights_version = 2`), update `benchmarks/network.json` |
| `#29` | 2026-12-18 | repository secrets (`CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID`, `GEMINI_API_KEY`, `GROQ_API_KEY`) and expiry dates in `docs/FINDINGS.md` |
| `#35` | 2026-12-18 | confirm open decisions D6, D8, and D23 (`tera-subnet` / `tera-finops`) |
| `#31` | 2026-12-22 | repository About description, FinOps/Bittensor topics, and deployed portal homepage URL |
| `#32` | 2026-12-23 | three `$0` `x86_64` miner VMs (2x OCI `E2.1.Micro` + 1x Azure `B2ats_v2`, 2 GB swapfile, prebuilt venv, 3 distinct strategies) and portable validator (local `arm64` laptop now, lift-and-shift to OCI Ampere A1 `2 OCPU / 12 GB` Always Free or AWS/GCP free-credit `x86_64` VM; see `docs/SCALING_HOSTING.md`) |
| `#33` | 2027-01-05 | five interviews with DBAs, FinOps leads, or database engineers covering SQL and Python ORM bottlenecks |
| `#34` | 2027-01-10 | pitch deck draft and 3 to 5 minute demo video |
| `#36` | 2027-01-12 | HackQuest submission |

## What the owner runs

- `PGFIN_HUMAN_UPDATE=1 cargo xtask protect-tests --update --base origin/main` in an interactive terminal on every pull request that modifies `crates/tera-spec-tests/**` or another protected path (section 12.2). Without the re-recorded manifest, `main` goes red after merge.
- The release pull request of `release-please` on `main` (carrying the repository version across `Cargo.toml`, `Cargo.lock`, `sidecar/pyproject.toml`, and `web/package.json` once `#78` lands).
- Live checks on the Bittensor testnet (`test`): `scripts/check_testnet.sh --skeleton` (`#5`) and `scripts/check_testnet.sh --soak` (`v0.4.0`). CI never runs live chain checks.
