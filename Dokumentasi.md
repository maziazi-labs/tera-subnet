# PostgreSQL FinOps Optimizer Subnet — Technical Specification

Project: `tera-subnet`. Repository: `https://github.com/maziazi-labs/tera-subnet` (public, organisation `maziazi-labs`, licence Apache-2.0). Target: 2026 Bittensor Global Hackathon, Track 1 (Build a Subnet).
Spec version: 4 (2026-12-26). Final submission: 2027-01-12 23:59 UTC+8 `[R]` (HackQuest page, §16).
Language: English (repo document). Author role: Claude Code (architecture/spec). Implementation: ZCode. Review: Claude Code → `REVIEW_NOTES.md`.
Languages of the code base (D16, D20): **Rust** for everything that is not the Bittensor SDK (validator, miner, SQL analysis, scoring, sandbox, CLI, build tooling); **Python 3.12** only for the thin sidecar that calls the Bittensor SDK v11; **TypeScript** for the web portal; shell only as glue. No Go. Solidity is not used in the MVP (§1.4).

**Status:** draft for implementation. Owner decisions D1–D29 are recorded in §15.2. Open input: D6 (final scale factor needs a measurement), D8 (GitHub handle `@maziazi` to be confirmed), D23 names of crates and binaries. Version 1 went through EGM review stages 5–9 on 2026-12-12 and its findings were resolved in version 2 (`egm-review/goldfish_review_report.md`). Version 3 changes the architecture (Rust, sidecar, monorepo, portal, versioning) and has **not** been re-reviewed. Version 4 specifies generated tasks and the simpler incentive (issue #135).

## Contents

0. How to read this document
1. Scope, goals, decisions, corrections, alternatives
2. Platform facts: Bittensor SDK v11
3. Architecture and round timeline
4. Repository layout (monorepo)
5. Interfaces (miner HTTP, wire types, errors, sidecar protocol, web data)
6. Interface contracts (Rust)
7. Scoring specification
8. Sandbox specification
9. Anonymizer, privacy, and tooling
10. Benchmark tasks
11. Test-first plan
12. Test protection, iteration rules, commit plan, calendar, versioning and releases
13. Economics, market, and evidence
14. Deferred scope (Phase 1.5 and later)
15. Risks, decisions, unverified items
16. Sources and verification log
- Appendix A. Task definitions (queries, schemas, generators)
- Appendix B. Phase 2 profiler findings
- Appendix C. Glossary and notation
- Appendix D. Review disposition (2026-12-12)

The web portal and the documentation system are specified in `FRONTEND_SPEC.md` (a local planning file, not tracked); §4, §5.7, §12.7, and D19–D20 here are the parts that bind the code base.

---

## 0. How to read this document

- **Authority.** This file supersedes the source Google Doc ("PostgreSQL FinOps Optimizer Subnet", text saved for review at `egm-review/context/source_google_doc.txt`). Material deviations from the source are listed in §1.3. Constants that the source does not define are tagged `[A]` where they are introduced (§3.1, §7.8).
- **Evidence tags.** A claim carries the tag of its strongest support. Two tags on one claim mean each supports a different part of it.
  - `[V]` executed on 2026-12-12 by a script kept in `tooling/prototypes/` (repo path), result recorded in §16.
  - `[D]` taken from official documentation fetched on 2026-12-12 (URL in §16).
  - `[R]` reported by a research pass with a source; not re-checked. Re-verify before quoting in the README or pitch deck.
  - `[A]` design decision by the spec author, open to owner override (§15.2).
  - `[U]` unverified. `unverified-live` in `TASKS.md` = needs a testnet run; `unverified-local` = needs a local measurement.
- **Build order.** Tests first (§11), then code (§12.5). Protected tests may not be edited to make code pass (§12).
- **Hard rule (legacy API).** Code must not use the v10 networking stack, the old CLI packages, or the old header scheme. Exact forbidden tokens, allowed exceptions, and the check are in §11.3.
- **Hard rule (language boundary).** Python appears only in `sidecar/` and does only what §5.6 lists: sign, verify, read the chain, set weights. Scoring, guard, dedup, sandbox, and policy logic are Rust. The check is a review rule and the size target of §5.6.
- **Notation.** Corrections `C-nn`, decisions `D1…`, risks `R-nn`, commits `CM-nn`, tests `S1-a…`. Score symbols (`R`, `C`, `I`, `G`, `D`, `E`, `X`, `P`, `L`) are defined once in §7.1 and Appendix C; they are unrelated to the bracketed evidence tags or to the ID prefixes above.
- **Greenfield.** The repository is new; every path in §4 is a file to create.

---

## 1. Scope, goals, decisions, corrections, alternatives

### 1.1 Problem, goals, and product

**Problem.** PostgreSQL is often the largest line in a team's managed-database bill because of over-provisioned IOPS and RAM. Tuning queries and indexes by hand needs a performance engineer. Automatic advisors recommend indexes but do not prove that a rewrite returns identical results.

**Product.** Miners compete to return, for a PostgreSQL 16 query, (a) a rewritten query and (b) at most 3 new indexes. The result must be identical to the baseline. Validators score the drop in **buffer accesses** (`shared hit + shared read + temp read + temp written`, called "Buffer I/O" in this document) and planner cost in an ephemeral, network-less PostgreSQL 16 container, and set weights on-chain through a Python sidecar. A standalone anonymizer CLI shows how a customer would hide schema names and literals before sending SQL; the customer job path itself is deferred (§14). A web portal (TypeScript) presents the product for database engineers and the mechanism for Bittensor reviewers, from the same repository (§4, `FRONTEND_SPEC.md`).

**Goals (measurable, MVP).**

| ID | Goal | Evidence at submission |
| --- | --- | --- |
| G-1 | A subnet registered on `test`, activated, with ≥1 validator and ≥3 miners completing ≥10 rounds, with weights revealed on-chain | `scripts/check_testnet.sh` log, netuid, metagraph dump |
| G-2 | At least one benchmark task where a testnet miner reaches ≥50 % lower Buffer I/O than the anchor baseline with equivalence verified | round record JSON |
| G-3 | The seven adversarial scenarios (§11.1) pass locally on every commit | `make verify` output |
| G-4 | README table comparing 1-shot LLM, single agent with `EXPLAIN` loop, and N-miner best-of-N on ≥2 tasks at equal budget (§13.3) | `benchmarks/empirical/` |
| G-5 | ≥15 merged PRs by 2026-12-22 and no single large final commit | git log |
| G-6 | Releases follow the train of §12.7 (v0.1.0 by 12-18 … v1.0.0 by 01-11) with GitHub Release assets and GHCR images; the portal is deployed and linked from the repository | Releases page, repository "About" website field |

### 1.2 Phases and MVP cut line

| Phase | Scope | Status in this spec |
| --- | --- | --- |
| 1 (MVP) | Rewrite + index optimisation, signed HTTP, sandbox, scoring, adversarial tests, testnet, standalone anonymizer CLI, web portal, versioned releases | normative |
| 1.5 | Customer job path (`/v1/jobs`), PR builder, USD estimator | deferred, non-normative sketch (§14) |
| 2 | Python optimizer (2-pass profiler, ruff + radon gate), GitHub App | findings only (Appendix B) |
| 3 | Python→Rust (PyO3/maturin), TEE (Targon) | out of scope |

**Priority inside Phase 1.** If the schedule slips, cut from the bottom of this table first.

| Tier | Items |
| --- | --- |
| Must | testnet walking skeleton (CM-05, release v0.1.0); scoring with hard cap; SQL guard; sandbox; generated task per round over the four families (§10.4); adversarial scenarios S1–S5 and S6-a/b/c; versioning and release pipeline (§12.7); README table on 2 tasks; portal routes `/`, `/benchmarks`, `/network`; demo video; pitch deck |
| Must-minus (the fallback if only CM-01 to CM-16 land) | one family pair (`tpch_q18_large_volume`, `oss_django_orm_pagination` templates); one global ranking with one EMA per hotkey; a guard with rules 1 to 5 and B-tree and `INCLUDE` indexes only; an `echo` miner; the release pipeline; the portal home page with the evidence table |
| Should | all four families in the generator; S6-d/e; anonymizer CLI (tokenise, de-anonymise, JSON-key masking); LLM-loop miner beyond the echo miner; portal `/docs` and `/whitepaper` content; cost estimator on `/benchmarks` |
| Stretch | strict stats export; protection mechanisms M3, M5, M8; `linux/arm64` images and macOS binaries |

De-scope order: Phase 1.5 → M3/M5/M8 → arm64 and macOS assets → stats export → templates beyond the Must-minus pair (the generator keeps the `tpch_q18_large_volume` and `oss_django_orm_pagination` templates) → anonymizer CLI → cost estimator → `/whitepaper` polish. Schedule fallback: if CM-12 is not green by 2026-12-24, the guard ships rules 1 to 5 with B-tree indexes only, and the rest of §6.3 becomes Should. The portal is capped at CM-25 to CM-27 because a good-looking site over a shallow mechanism is the pattern the judges warn about.

### 1.3 Corrections and deviations from the source document

| # | Source document says | Finding | Action |
| --- | --- | --- | --- |
| C-01 | Headers `X-BT-Hotkey/Timestamp/Nonce/Signature`; nonce = UUIDv4; tolerance 30 s; signature over `Timestamp + Nonce + SHA256(body)` | `[V][D]` Official scheme is `btauth/1`: headers `X-Bittensor-Version/Hotkey/Receiver/Nonce/Signature` (+`X-Bittensor-Crypto` only for non-sr25519). Nonce = unix time in **nanoseconds**. Default freshness 10 s past, 2 s future. Signature covers 8 lines. | Use `bt.http_auth.sign/verify` only (§2.4). |
| C-02 | `tempo: 100–360`, `weights_rate_limit: 100` as configurable | `[D]` Owner may set `tempo` only within 360–50,400 (default 360). `weights_rate_limit` is root-only (default 100). | `tempo=360`; design for a 100-block weight cadence (§2.6). |
| C-03 | "Finney Testnet" (also in the portal reference document) | `[V]` `finney` = **mainnet**; testnet is `test`. The SDK's convenience `bt.set_weights()` defaults to `network="finney"`. | Say "Bittensor testnet (`test`)" everywhere; the sidecar fixes the network at start and the convenience function is banned (§11.3). |
| C-04 | Faucet "sekitar 3–5 TAO" for the testnet | `[V]` `btcli query subnet-registration-cost -n test` returned **τ1.0** on 2026-12-12; mainnet returned **τ178.9**. The docs state a default floor of 1,000 TAO `[D]` (`bittensor.com/docs/guides/subnets`); the live value is lower. A research pass reported a 100 TAO lock from an old SDK template `[R]`. Cost doubles per registration and decays. | Testnet registration is affordable; read the cost again right before registering. |
| C-05 | R = shared hit + shared read | `[A]` Spill moves I/O into temp files, which the source ignores. `[D]` PostgreSQL docs: temp blocks are reported by `BUFFERS`, and upper-node counts include children. | R = shared_hit + shared_read + temp_read + temp_written from the **top plan node** (§7.1). |
| C-06 | `X_i` soft penalty only | `[V]` With k=0.5 and ratio 2.0, X=0.417; a 90 %-I/O-cut spammer scores 0.333, above an honest 40 % R-cut with no cost cut (0.300, §7.3). | Add hard gate `index_ratio > 1.0 ⇒ G=0` and max 3 new indexes (§7.4). The hard cap does not close the region between ratios 0.25 and 1.0 (§7.3 case G). |
| C-07 | "First unique submitter gets D=1.0" | `[A]` Arrival order differs per validator, so weights would differ. Miners cannot see each other's answers inside a round. | Deterministic order key from a seed miners cannot know before they answer (§7.5, D3, D10). |
| C-08 | Sybil mitigation = hash dedup + Top 15 % | `[A]` Equivalent but non-identical solutions escape hash dedup. `[V]` `bt.MetagraphNeuron` has a `coldkey` field; fetching it live is `[U]`. | Add coldkey grouping (§7.5, D4). |
| C-09 | `most_common_vals`, `histogram_bounds` exported "without customer data" | `[A]` MCVs and histogram bounds are customer values. | Strict stats export (§9.2, D5). |
| C-10 | TPC-H SF 0.5–1 with `statement_timeout=5000ms` on 1 CPU | `[A]` The baseline would probably exceed 5 s. `[U]` unverified-local: needs measurement. | Default SF 0.1, baseline wall-time rule (§8.5, D6). |
| C-11 | JOB (IMDb) as dataset | `[D]` The IMDb snapshot is 3.6 GB as CSV (2013) and released for non-commercial use (VLDB 2015). TPC-H data must be labelled "derived from TPC-H" `[R]`. | `job_17a_multi_join` runs on a synthetic JOB-like schema; the real IMDb subset is stretch (§10.1, D6). |
| C-12 | "pembobotan evaluasi 30 %" | This is the judging weight of the Incentive Design criterion, not a scoring weight. | Ignored for scoring. |
| C-13 | "Tiered Softmax (γ=2.0)" | Ambiguous. | Power-normalisation `w ∝ E^γ` over one global ranking; no tiers (§7.6, D7, D29). |
| C-14 | Checkpoint #2 13–22 Dec via Typeform; results 16 Jan | `[R]` HackQuest lists 14–22 Dec, no Typeform found; announcement 19 Jan 2027; organizer holiday 23 Dec–3 Jan. | Plan the testnet run so it does not depend on organizer help (§12.6). |
| C-15 | (silent) `max_allowed_uids` 64 | `[D]` Default 256, floor 64, trim limited to once per 216,000 blocks. | Keep 256 (§2.6). Top-K sizing uses the number of evaluated miners, not the UID cap. |
| C-16 | Top 15 % of miners above θ with γ=2 and EMA η=0.2 | `[A]` The source defines sub-specialisations but no weights between them. | One global ranking with `K=max(1, ceil(0.15·n))` where `n` = evaluated miners, and one EMA per hotkey (§7.6, D29). |
| C-17 | Dollar estimator, PR generator, and customer flow are part of the Phase 1 commodity (checklist 1.1) | `[A]` They need a synthetic-data generator and production scaling that do not exist yet. | Moved to Phase 1.5 and out of the MVP claims (§14, D15). |
| C-18 | `sqlfluff` for the maintainability gate | `[V]` Layout and capitalisation rules fail valid queries (27 violations on one TPC-H query). `sqlfluff` is Python, and no Python may sit in the validator's decision path (D16). | The runtime gate is Rust counts plus two rules (D24, §9.3); `sqlfluff` runs only in CI on the five task queries, with the objective rule subset. |
| C-19 | Baseline is the previous winner for the next round (Recursive Baseline Ratchet) | `[A]` Scores shrink toward zero as the baseline converges, and per-validator champion state diverges. | Fixed anchor baseline for scoring; no champion and no copy rule (§7.7, D11 superseded by D29). |
| C-20 | Hidden randomized tests, no seed source named | `[A]` A seed derived from a public block hash lets miners compute hidden sets. | Hidden sets derive from the hash of a finalized block after the collection deadline (§3.1, §8.3, D10). |
| C-21 | Dataset seed mutation per epoch | `[A]` Replaced by two fixed dataset instances with different seeds, because per-epoch rebuilds are expensive. | Equivalence is tested on both instances (§8.1); the PR wording is "tested equivalent", never "proof". |
| C-22 | Two passes: tracemalloc then sys.monitoring, because they conflict | `[V]` They can run together with identical event counts; the valid reason for two passes is measurement contamination. | Appendix B. |
| C-23 | Portal reference document: the sidecar contract is "FastAPI … Signed Requests `X-BT-*`" | `[V][D]` The sidecar speaks JSON Lines over a Unix socket (§5.6); the miner's HTTP service is Rust (`axum`) and uses `X-Bittensor-*` (C-01). | Generated API reference comes from `schemars` JSON Schemas, not from FastAPI/OpenAPI (§5.1). |
| C-24 | Portal reference document: whitepaper and docs present a "Recursive Baseline Ratchet" | `[A]` The scoring baseline is the fixed anchor; there is no champion (C-19, D11 superseded by D29). | Docs and portal say "fixed anchor baseline"; "ratchet" is not claimed. |
| C-25 | Portal reference document: guard, hash, and anonymizer use "sqlglot/pg_query"; `pg_query` provides the canonical hash | `[D]` `pg_query` is the only parser (D17); its `fingerprint` ignores constants and substitutes aliases, so it is not the canonical hash (§9.5). | The canonical hash is custom code over the parse tree. |
| C-26 | Ranking pasted in the session: `pg_query` is "identical to PostgreSQL 16"; sqlparser-rs has a 28.7–30.1 % false-positive rate on 4,505 PostgreSQL queries | `[D]` The crate version `18.1.0` embeds the PostgreSQL **18** grammar. `[R]` The 28.7–30.1 % figure appears in a Databend benchmark discussion, not as a result on 4,505 PostgreSQL queries; the `sql_ast_benchmark` site says reference bindings are exact on their home dialect. | `pg_query` is kept as the only parser for its exactness, with the PG18-versus-16 caveat of §6.3. |
| C-27 | Portal reference document: images multi-arch (`amd64`, `arm64`), binaries for Linux and macOS | The owner's later instruction: build `linux/amd64` on GitHub Actions. | `linux/amd64` and `x86_64-unknown-linux-gnu` are required; arm64 and macOS are stretch (V-12). |
| C-28 | Portal reference document: AI-agent files (`AGENTS.md`, `TASKS.md`, …) are untracked; `Dokumentasi.md` and `docs/` are public | consistent with the repository policy | D22; protection rules therefore live in tracked `CONTRIBUTING.md` and CI, with `AGENTS.md` as a local convenience (§12.2). |

### 1.4 Non-goals (MVP)

No auto-merge, no DDL on customer production, no GPU, no UDFs, no extensions beyond `pg_trgm` and `btree_gin`, no multi-mechanism subnet, no Windows support, no customer job path, no Go. **No Solidity:** nothing in the MVP needs an EVM contract; a pay-per-verified-win escrow on Bittensor's EVM is a Phase 1.5 idea and is `[U]`.

### 1.5 Alternatives considered

| Decision | Chosen | Rejected alternatives and why |
| --- | --- | --- |
| Cost metric | Buffer accesses (hit+read+temp) at 75 %, planner cost at 25 % | Wall time: CPU-dependent. Planner cost alone: depends only on statistics, easy to game. Instruction counts: not available from PostgreSQL. |
| Sandbox isolation | Docker container per candidate, no network | gVisor/Firecracker: stronger but slower to set up; revisit for mainnet. Shared PostgreSQL with per-candidate schemas: candidates share one process (D14). |
| Sandbox lifecycle | Container per candidate from an image with baked data (start 0.35–1.26 s `[V]`) | One container per round with template databases: cheaper but candidates share a process. Persistent container: weakest isolation. |
| Hidden-set seed | Hash of a finalized block after the deadline | Public start-block seed: derivable. Per-validator secret: validators can disagree on borderline equivalence failures. |
| Baseline policy | Fixed anchor only (D29) | Moving baseline (source): erodes the score and needs replicated state. Published champion with copies earning 0: extra per-task state and a short life when the task changes every round (removed by D29). |
| Dedup | Hash/plan/coldkey clusters, deterministic lottery order (D3, D4) | Equal split `1/n`: simpler, but weakens the copy penalty and lets one operator with distinct plans collect extra weight. One ticket per coldkey: removes the per-hotkey ticket advantage but changes D3. |
| Weight shaping | Power-normalisation (γ=2) | Softmax: needs a temperature, no clear benefit. Rank-based weights: discards score magnitude. |
| Tiering | One global ranking, one EMA per hotkey (D29) | Three tiers with per-tier EMA (D13): keeps stale EMAs when there are few miners and loses its purpose when the task changes every round; removed by D29 (§7.6). |
| Anonymizer role | Standalone local CLI (D15) | Validator-side per-epoch tokenisation of public tasks: needs a rename layer for the baked dataset and does not hide query structure. |
| Equivalence compare | Row comparison in the Rust evaluator for every executor | In-database digest: PostgreSQL-only, so the unit-test executor would not exercise the production path. |
| SQL parsing | `pg_query` only (D17) | `sqlparser` as a second parser: pure Rust and fast, but it is not PostgreSQL's parser, it can reject valid PostgreSQL, and the two parsers need a conflict rule. sqlglot and pglast: Python, so they stay frozen as prototypes. Keeping a Python oracle alive: double maintenance (the corpus is frozen as JSON instead). |
| Auth | `bt.http_auth` in the sidecar | Hand-rolled btauth/1 in Rust: possible (the format is public, with golden vectors) but re-implements replay protection and receiver binding in security-critical code for no gain. |
| Rust ↔ Python boundary (D16) | Rust main process, Python sidecar over a Unix socket, five commands | PyO3 with Python as the main process: orchestration stays in Python. A Rust Bittensor client: no official crate exists; `bittensor-rs 0.1.1` is third-party, last updated 2025-12-27, v11 and timelock support unverified `[V]` (crates.io). |
| Version scheme (D21) | one repository version via release-please | per-package versions: more tags and no benefit for a repository that ships one subnet. |

---

## 2. Platform facts: Bittensor SDK v11 and the toolchain

`[V]` = executed on 2026-12-12 against `bittensor==11.3.11` in a clean venv (Python 3.12.10) by the scripts in `tooling/prototypes/bittensor/`, or read live from crates.io and npm; `[D]` = official docs (§16).

### 2.1 Version pins

| Component | Pin | Note |
| --- | --- | --- |
| Rust | toolchain `1.99.0` in `rust-toolchain.toml`, edition 2024 `[A]` | `cargo 1.99.0` and `rustc 1.99.0` are installed on the development machine `[V]` |
| Rust crates | `tokio 1.54`, `axum 0.8`, `reqwest 0.13`, `serde 1`, `serde_json 1`, `schemars 1`, `toml 1`, `clap 4`, `thiserror 2`, `anyhow 1`, `uuid 1`, `sha2 0.11`, `blake2 0.11`, `libm 0.2`, `ipnet 2`, `tracing 0.1`; dev: `proptest 1`, `cargo-nextest 0.9`, `cargo-deny 0.22` | latest on crates.io 2026-12-12 `[V]`; exact versions come from `Cargo.lock` |
| `pg_query` | `18.1.0` | embeds the PostgreSQL **18** parser (§6.3); versions `6.2.x` (the 17 line) and `5.1.x` exist `[V]`; compiles C code at build time |
| Python (sidecar only) | `>=3.12,<3.13` | the SDK supports 3.10–3.14 `[D]` |
| `bittensor` | `==11.3.11` | one package: SDK **and** `btcli`; replaces `bittensor-cli` and `bittensor-wallet` `[D]`; latest on PyPI 2026-12-12 `[V]` |
| sidecar dev tools | `pytest`, `ruff==0.17.7`, `radon==6.0.1`, `jsonschema` | `[V]` ruff and radon behaviour on 3.12 |
| Web | `astro 7.5`, `@astrojs/starlight 0.43`, `@astrojs/react 7.1`, `react 19.3`, `tailwindcss 4.3` with `@tailwindcss/vite`, `typescript 7.0`, `wrangler 4.173` | latest on npm 2026-12-12 `[V]`; Astro 7.5 requires Node ≥ 22.23.4, so the CI container image must be checked (`unverified-local`) |
| Frozen prototypes (not dependencies) | `sqlglot 30.40.0`, `pglast 8.9`, `sqlfluff 4.6.0` | evidence only, `tooling/prototypes/` |

Install the SDK: `uv venv && uv pip install bittensor` `[D]`. A legacy `~/.bittensor/config.yml` makes v11 `btcli` print a warning and ignore the file `[V]`; migrate with `btcli config set`.

### 2.2 v10 → v11 mapping (forbidden → required)

`[V]` on 11.3.11, absent: `bt.Axon`, `bt.Dendrite`, `bt.Synapse`, `bt.StreamingSynapse`, `bt.Keypair`. Present: `bt.Wallet`, `bt.Client`, `bt.Subtensor`, `bt.SetWeights`, `bt.CommitWeights`, `bt.RegisterSubnet`, `bt.StartCall`, `bt.ServeAxon`, `bt.BurnedRegister`, `bt.set_weights`, `bt.http_auth`, `bt.sp_core`, `bt.Policy`, `bt.tao`.

| v10 (forbidden) | v11 (use, inside the sidecar) |
| --- | --- |
| `bt.Axon(...)`, `axon.attach/serve/start` | the Rust `axum` service; publish the endpoint with `btcli tx serve-axon` or the `ServeAxon` intent |
| `bt.Dendrite(...)` | `reqwest` in Rust; headers from the sidecar's `sign_request` |
| `bt.Synapse` subclasses | wire types in Rust (§5.3); signing covers raw bytes |
| `bt_header_dendrite_*` headers | `X-Bittensor-*` (btauth/1) |
| `subtensor.set_weights(wallet, netuid, uids, weights)` and the convenience `bt.set_weights(...)` | `client = bt.Subtensor(network=<fixed at start>)` then `await client.execute(bt.SetWeights(netuid=…, uids=[…], weights=[…], version_key=…), wallet)`, reached only through the sidecar command `set_weights` |
| `commit_weights` / `reveal_weights` | `bt.CommitWeights` (timelock; chain auto-reveals). `bt.RevealWeights` only for legacy salt commits. |
| `register_subnet(wallet)` | `bt.RegisterSubnet()` / `btcli tx register-subnet` |
| `bittensor.utils.weight_utils.*` | removed; pass floats, the SDK clips, normalises, quantises to u16 |
| `version_key` = SDK version | defaults to **0**; the validator passes `SCORING_VERSION` (§12.7 V-8) |

The convenience function `bt.set_weights` is banned because its `network` parameter defaults to `"finney"` (mainnet) `[V]`. `bt.Client` is the async client; `bt.Subtensor` is sync and awaitable `[V]` (class MRO inspected). The `SetWeights` constructor signature is `(netuid, uids, weights, mechid, version_key, for_hotkey, raw_u16)` `[V]`; the docs also show a `weights={uid: w}` mapping `[D]`, so the sidecar uses the parallel lists that match the verified signature.

### 2.3 `btcli` v11 commands used (present in `--help` on 11.3.11 `[V]`)

```bash
btcli query subnet-registration-cost -n test --json          # τ1.0 on 2026-12-12 [V]
btcli tx register-subnet --dry-run -n test -w owner          # preview; cost is only known at execution
btcli tx register-subnet -n test -w owner                    # waits for NetworkAdded, returns netuid
btcli tx start-call --netuid <N> -n test -w owner            # owner-only, once; after the activation delay
btcli tx set-hyperparameter --netuid <N> --name commit_reveal_weights_enabled --value true -n test -w owner
btcli tx set-hyperparameter --netuid <N> --name weights_version --value <SCORING_VERSION> -n test -w owner
btcli sudo get --netuid <N> --name commit_reveal_weights_enabled -n test
btcli tx burned-register --netuid <N> -n test -w miner -H hk
btcli tx serve-axon --netuid <N> --ip <IP> --port 8091 -n test -w miner -H hk
btcli weights set --netuid <N> --uids 0,1,2 --weights 0.5,0.3,0.2 -n test -w val -H hk
btcli tx stake-burn --netuid <N> --amount-tao <X> -n test -w owner
```

Global flags `[V]`: `-n/--network {finney,test,local|ws://}` (default **finney**), `-w`, `-H`, `--wallet-path`, `--dry-run`, `--json`, `-y`. `btcli subnets create` is an alias of `tx register-subnet`. `tx set-hyperparameter` lists `weights_version` and `yuma3_enabled` as its settable names `[V]`. The argument names of `serve-axon` come from the docs `[D]`; only the command's presence is `[V]`.

Subnet lifecycle `[D]`: register → wait for the activation delay → `start-call` (without it the subnet earns nothing). Registration is limited to one per 7,200 blocks network-wide. The cost doubles per registration and decays over 100,800 blocks. The whole lock goes to the subnet's TAO reserve and is not refundable. Never mine on the subnet-owner hotkey: its miner emission is burned or recycled.

### 2.4 Signed requests (`btauth/1`) — the only inter-node auth, handled by the sidecar

Wire format `[V][D]` (the documented golden payload was reproduced byte for byte with `bt.http_auth.build_payload`):

| Header | Value |
| --- | --- |
| `X-Bittensor-Version` | `1` |
| `X-Bittensor-Hotkey` | sender SS58 |
| `X-Bittensor-Receiver` | receiver SS58 (**required**; `require_receiver=True` by default) |
| `X-Bittensor-Nonce` | unix time in nanoseconds (decimal string) |
| `X-Bittensor-Crypto` | omitted for sr25519 |
| `X-Bittensor-Signature` | `0x` + lowercase hex |

Signed payload = 8 lines joined by `\n`, no trailing newline: `btauth/1`, `sr25519`, `POST`, request target (percent-encoded wire form, e.g. `/v1/optimize?x=1`), `sha256(body)` in hex, `nonce_ns`, sender SS58, receiver SS58.

Local end-to-end test on FastAPI `[V]` (`tooling/prototypes/bittensor/e2e_sign.py`, kept as evidence; the production path is the sidecar):

| Case | Result |
| --- | --- |
| valid signed request | 200 |
| same request replayed | 401 `ReplayedRequest` |
| body altered after signing | 401 `BadSignature` |
| signed for another receiver | 401 `WrongReceiver` |
| nonce 60 s old | 401 `StaleRequest` (window 10 s) |
| different path signed | 401 `BadSignature` |
| header name case changed | 200 (names are case-insensitive) |

Rules for our code:

1. The Rust service passes the **raw body bytes** and the **percent-encoded request target** (taken from the raw request URI, not from a decoded path) to `verify_request`; nothing parses the body first `[D]`.
2. Never copy `X-Bittensor-Crypto` into the trusted scheme. The sidecar pins sender schemes from the metagraph snapshot (`configure_verifier(my_hotkey, trusted_sender_schemes={hotkey: CRYPTO_SR25519})`); an unknown sender raises `BadSignature` `[D]`.
3. Use a fresh nonce for every attempt. Retry at application level; a transport-level retry resends the same nonce and is rejected as a replay `[D]`.
4. The default `InMemoryNonceStore` is per process, so each node runs **one** sidecar process `[D]`.
5. Hosts need NTP. The window is 10 s past and 2 s future.
6. Authentication is not authorization: after `verify_request`, the Rust service applies the caller policy (§6.2).

### 2.5 Weights

- `await client.execute(bt.SetWeights(netuid=N, uids=[…], weights=[…], version_key=wv), wallet)` inside the sidecar: the SDK picks the plaintext or the timelock commit-reveal path, preflights registration and the rate limit, clips, normalises, quantises to u16, and drops zeros `[D]`.
- `commit_reveal_weights_enabled` defaults to **true**. While it is on, a plain `set_weights` extrinsic is rejected on-chain and the SDK sends a timelock-encrypted commit that the chain reveals after `commit_reveal_period` tempos (default 1); there is no manual reveal `[D]`. The timelock uses drand `[D]`, which is why the SDK, not a Rust re-implementation, makes the call.
- A validator needs a validator permit and stake ≥ `StakeThreshold` (mainnet ≈1,000 TAO-equivalent `[D]`; testnet value `[U]` unverified-live). The bootstrap route is `set-children` from a staked parent `[D]`.
- Weights are rate-limited per UID (default 100 blocks ≈ 20 min) `[D]`. A validator that has not set weights within `activity_cutoff_factor × tempo / 1000` blocks is masked out of consensus `[D]`.

### 2.6 On-chain hyperparameters (testnet)

| Parameter | Source doc | Verified value / rule | Our setting |
| --- | --- | --- | --- |
| `tempo` | 100–360 | owner range 360–50,400, default 360 `[D]` | **360** (≈72 min) |
| `immunity_period` | 4096 | default 4096; must exceed `commit_reveal_period × tempo` (=360) `[D]` | **4096** |
| `max_allowed_uids` | 64 | default 256, floor 64 `[D]` | leave 256 |
| `weights_rate_limit` | 100 | root-only, default 100 `[D]` | not settable; design for it |
| `commit_reveal_weights_enabled` | true | default true `[D]` | assert true at validator start (§6.6) |
| `commit_reveal_period` | — | default 1 tempo `[D]` | 1 |
| Yuma version | v2 | `yuma3_enabled` defaults to false, i.e. v2 `[D]` | leave off |
| `min_allowed_weights` | — | readable with `btcli query min-allowed-weights` `[V]` (command) | read at launch `[U]` unverified-live |
| `weights_version` | — | the SDK default `version_key` is 0 and the chain rejects a lower key than the stored one `[D]`; `btcli tx set-hyperparameter --name weights_version` exists `[V]` | the validator passes `SCORING_VERSION` as `version_key`; the owner sets the chain value at each scoring release (V-8) |

Emission split per tempo `[D]`: owner 18 %, miners ≈41 %, validators and their stakers ≈41 %.

### 2.7 Chain access the validator needs (all through the sidecar)

| Need | Sidecar command | Status |
| --- | --- | --- |
| current block, finalized block, block hashes | `sync_chain` (`block_hashes` argument) | SDK attribute names `client.block`, `client.finalized_block`, `client.block_info` are present `[V]`; semantics and return types `[U]` unverified-local |
| metagraph (hotkey, coldkey, axon `ip:port`, validator permit, stake) | `sync_chain` | namespace `client.subnets.metagraph` `[D]`; neuron fields `[V]` (`MetagraphNeuron`); live call `[U]` unverified-live |
| hyperparameters (`weights_version`, `min_allowed_weights`, `commit_reveal_weights_enabled`, `weights_rate_limit`) | `sync_chain` | commands `btcli query subnet-hyperparameters --json` present `[V]`; Python namespace `[U]` |
| set weights | `set_weights` | signature `[V]`; live `[U]` |
| publish endpoint | not a runtime command; `btcli tx serve-axon` in the runbook | command `[V]`; arguments `[D]` |

Fallback rule: when a Python namespace is missing or differs, the sidecar runs the matching `btcli … --json` command through `subprocess` and parses the JSON. Only `sidecar/src/tera_sidecar/commands.py` changes.

---

## 3. Architecture and round timeline

```
 miner host                                   validator host                                chain
┌───────────────────────┐ signed POST        ┌──────────────────────────────────┐        ┌───────────┐
│ tera-miner (Rust,axum)│◄──/v1/optimize─────│ tera-validator (Rust)            │        │ Subtensor │
│  strategy: echo|LLM|  │───solution JSON───►│  collect → evaluate → score      │        │  (test)   │
│  external             │                    │  sandbox = docker container      │        └─────▲─────┘
│        │ UDS          │                    │  per candidate (PG16, no net)    │              │
│  ┌─────▼──────┐       │                    │        │ UDS                     │              │
│  │ sidecar    │       │                    │  ┌─────▼──────┐                  │   SetWeights │
│  │ (Python)   │       │                    │  │ sidecar    │──────────────────┼──(timelock)──┘
│  └────────────┘       │                    │  │ (Python)   │◄── metagraph ────┘
└───────────────────────┘                    └──┴────────────┴──
 tera-finops anonymize (standalone, local; not connected to rounds in the MVP)
 web portal (Astro, Cloudflare Workers static assets) reads docs/, benchmarks/results.json, benchmarks/network.json
```

### 3.1 Round timeline (constants in `tera-core::config`, all `[A]`)

| Constant | Value | Meaning |
| --- | --- | --- |
| `ROUND_BLOCKS` | 120 | ≈24 min; above the 100-block weight rate limit `[D]` |
| `round_id` | `block // ROUND_BLOCKS` | |
| `round_start_block` | `round_id × ROUND_BLOCKS` | |
| `COLLECT_BLOCKS` | 50 | ≈600 s for miners to answer |
| `deadline_block` | `round_start_block + COLLECT_BLOCKS` | |
| `EVAL_END_MARGIN_BLOCKS` | 10 | evaluation must end this many blocks before the next round |
| `TASK_FAMILIES` | `[tpch, job, audit, django]` | order of the family draw of `generate_task` (§10.4); replaces the fixed `TASK_ORDER` |
| `PUBLIC_SEED` | `blake2b(block_hash(round_start_block))`, 16-byte digest | generated task and public parameter sets (§10.4) |
| `RESULT_SEED` | `blake2b(block_hash(deadline_block))`, 16-byte digest, from a **finalized** block | hidden parameter sets, dedup order key (D10) |

`RESULT_SEED` does not exist until `deadline_block` is finalized, which is after every miner has answered; a miner cannot compute it. All validators derive the same value. A validator that restarts re-derives it from chain data through `sync_chain`.

Round steps:

1. Derive `round_id`; generate the task from `PUBLIC_SEED` and a draw index, probing draws in order until one is accepted (§10.4); derive public parameter sets from `PUBLIC_SEED` (§10.3).
2. Read the metagraph (`sync_chain`). Query every miner with a served axon, except the subnet-owner hotkey, with a signed `POST /v1/optimize` (§5). No incentive-based filter: new miners must be queried.
3. Collect answers until `deadline_block`.
4. Wait until `deadline_block` is finalized, derive `RESULT_SEED`, derive hidden sets.
5. Self-test the anchor baseline (§8.4), evaluate candidates.
6. Score, dedup, top fraction, EMA (§7).
7. Persist the round record (§6.1).
8. Submit weights (§6.6) if the chain's rate limit allows it.

### 3.2 Time budget

| Item | Value | Basis |
| --- | --- | --- |
| Round | 1,440 s | 120 blocks × 12 s |
| Collection | 600 s | `COLLECT_BLOCKS` |
| Evaluation window | ≈720 s | 1,440 − 600 − 10 blocks margin (120 s); finality lag shortens it by a few blocks `[U]` |
| Per-candidate hard budget | 60 s | `CANDIDATE_BUDGET_S` `[A]`; expected ≈40 s (container start 0.35–1.26 s `[V]`, indexes, 8 equivalence queries, 9 measured explains) `[U]` unverified-local |
| Concurrency | 2 containers | `MAX_CONCURRENT_SANDBOXES` |
| Capacity | `floor(720 × 2 / 60) = 24` candidate slots | minus 2 for the anchor self-test (2) |
| Task draw probe | ≤ 200 s worst case | `MAX_TASK_DRAWS = 4` × (10 s container + 2 × 20 s query); runs inside the 600 s collection window (§10.4) |
| `MAX_EVAL_PER_ROUND` | 16 | conservative |

If more than `MAX_EVAL_PER_ROUND` miners answered, candidates are evaluated in ascending `blake2b(RESULT_SEED ‖ hotkey)` order; miners not reached keep their EMA unchanged and are not penalised. If evaluation overruns the window, the remaining candidates are skipped the same way.

### 3.3 What validators agree on, and what they do not

Validators agree on: the task, the public and hidden parameter sets, the anchor baseline, the dedup order, and the scoring function. They do **not** necessarily agree on the set of answers, because each validator queries miners independently and LLM miners are non-deterministic. Two mitigations:

1. **Miner contract:** a miner returns the same solution for the same `(task_id, round_id)` to every validator (answer caching, §6.8).
2. **Accepted limit:** the EMA state (§6.10) is local to each validator; a new or restarted validator starts every hotkey at 0 and records `ema_cold_start = true` (R-12).

---

## 4. Repository layout (monorepo)

One repository, `maziazi-labs/tera-subnet`, holds the Rust engine, the Python sidecar, the documentation, the web portal, and the benchmark data, so that code, specification, and published numbers are always at one revision (D19). All paths are new files.

```
tera-subnet/
├── Cargo.toml                      # workspace; [workspace.package] version, edition, rust-version
├── Cargo.lock
├── rust-toolchain.toml             # channel pinned to the version used in §2.1
├── clippy.toml  rustfmt.toml  deny.toml
├── LICENSE                         # Apache-2.0, full text (written)
├── README.md                       # tracked: install, architecture, evidence table, links to the portal and releases
├── Dokumentasi.md                  # tracked: this file
├── CONTRIBUTING.md                 # tracked: PR rules, protected paths, Conventional Commits (§12.7); the enforceable form of the agent rules
├── CHANGELOG.md                    # generated by release-please; never edited by hand
├── release-please-config.json  .release-please-manifest.json
├── .gitignore                      # §12.7 block: AI-context files stay untracked
├── Makefile                        # verify, verify-full, hooks, unlock-tests (§12.4)
├── release-gates.toml              # the release train of §12.7 as data for `cargo xtask release-check`
├── Dockerfile                      # validator/miner image: Rust binaries + Python sidecar venv
├── .github/CODEOWNERS
├── .github/workflows/pipeline.yml  # one pipeline (§12.7)
├── crates/
│   ├── tera-core/                  # serde types, JSON Schema (schemars), error codes, constants, config
│   ├── tera-sql/                   # guard, index rules, canonical hash, plan-shape hash, SQL gate, anonymizer (pg_query)
│   ├── tera-scoring/               # pure engine: formula, dedup, top fraction, EMA (libm)
│   ├── tera-tasks/                 # task generator, family templates, parameter sampling, lock file
│   ├── tera-sandbox/               # image recipe helpers, container runner, executors, measurement, equivalence
│   ├── tera-sidecar-client/        # spawns and supervises the sidecar; JSON-lines client over a Unix socket
│   ├── tera-validator/             # binary: round runner, evaluator, miner client, store
│   ├── tera-miner/                 # binary: axum service, answer cache, strategies
│   ├── tera-cli/                   # binary `tera-finops`: anonymize, deanonymize, lock-task, lint-sql, version
│   └── tera-spec-tests/            # test-only crate: protected spec tests, fakes, the pending macro (§11)
├── xtask/                          # `cargo xtask`: protect-tests, release-check, sync-docs, gen-schema
├── sidecar/                        # Python 3.12, distribution `tera-sidecar`, import `tera_sidecar`
│   ├── pyproject.toml              # pins bittensor==11.3.11; ruff and radon config
│   ├── src/tera_sidecar/{server.py,commands.py,wallet.py}
│   └── tests/                      # pytest: golden btauth vectors, fake chain
├── packages/                       # distribution recipes: sidecar wheel, release tarball assembly
├── docs/                           # tracked public docs (Starlight source); the single source of truth for the portal
│   ├── getting-started/  architecture/  incentive-mechanism/  operators/  whitepaper/
│   ├── reference/                  # generated: cli.md, protocol-api.md, sidecar-protocol.md, core-functions.md
│   ├── EXECUTION.md                # waves, lanes, and what blocks what: the map behind the GitHub issues
│   └── FINDINGS.md                 # every CI/CD, SDK, or sandbox finding, written the day it is found
├── web/                            # Astro + Starlight + React islands + Tailwind v4, TypeScript (FRONTEND_SPEC.md)
├── benchmarks/
│   ├── results.json                # produced by the empirical run, read by web/
│   ├── network.json                # chain snapshot for the /network page
│   └── empirical/                  # raw runs, PLAN.md (pre-registered)
├── deploy/                         # sandbox Dockerfile.template, postgresql.conf, dataset builders, testnet.md
├── tests/
│   ├── golden/                     # PROTECTED JSON fixtures: scoring_golden, sql_attack_corpus, canonical_hash_vectors, anonymizer_cases, btauth_vectors, plans/<task_id>.json
│   ├── fixtures/sql/               # the five task queries as .sql (lint targets, §9.3)
│   ├── pending.toml                # not-yet-implemented tests (§12.3)
│   └── protected.manifest          # §12.2
└── tooling/prototypes/             # frozen Python evidence (§16); not maintained, not imported
```

Local files that are **not** tracked (D22): `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, `TASKS.md`, `PLAN.md`, `SPEC.md`, `FRONTEND_SPEC.md`, `DESIGN.md`, `*.plan.md`, `*.spec.md`, `.claude/`, `.cursor/`, `.agent/`, `.egm/`, `egm-review/`. The web build reads only `docs/`, `benchmarks/results.json`, and `benchmarks/network.json`, so these files never reach the deployed site.

---

## 5. Interfaces

### 5.1 Conventions (miner HTTP service)

- JSON, UTF-8, `Content-Type: application/json`. Request body cap 256 KiB, enforced by an axum layer that checks `Content-Length` and counts streamed bytes before the body is parsed.
- All `/v1/*` endpoints require `btauth/1` headers. `GET /healthz` is unauthenticated and returns `{status, version, git_sha}`; `git_sha` comes from the `GIT_SHA` build argument.
- Every response carries `X-Request-Id`: a middleware generates a UUIDv4 before parsing; if the body later parses and has `request_id`, error envelopes use that value.
- **Check order:** body size (413) → media type (415) → authentication (401, by the sidecar's `verify_request`) → caller policy (403, in Rust from the metagraph snapshot) → rate limit (429) → JSON parse (400) → `schema_version` pre-check (422 `SCHEMA_VERSION_UNSUPPORTED`) → schema validation (422 `SCHEMA_INVALID`).
- **Limits `[A]`:** 20 requests per minute per verified hotkey; at most `MINER_MAX_CONCURRENCY = 2` concurrent optimize requests (503 `BUSY` beyond that).
- Error envelope for every non-2xx response:

```json
{ "error": { "code": "AUTH_STALE", "message": "nonce outside the 10 s past / 2 s future window",
             "request_id": "5f6c…", "retryable": true, "details": {} } }
```

- `schema_version` is `"1"`. Every type is `#[serde(deny_unknown_fields)]`; `notes` is a declared optional field.
- JSON Schemas for all wire types are generated from the Rust types with `schemars` by `cargo xtask gen-schema` and committed to `docs/reference/`.

### 5.2 Miner endpoints

| Method | Path | Caller | Purpose |
| --- | --- | --- | --- |
| POST | `/v1/optimize` | validator with permit and stake ≥ `MIN_VALIDATOR_STAKE` | submit a task, receive a solution |
| GET | `/healthz` | anyone | liveness |

The validator exposes no HTTP endpoint in the MVP. `/v1/jobs` is deferred (§14).

### 5.3 Wire types (`crates/tera-core/src/wire.rs`, authoritative)

Structural validation only. Policy limits (3 indexes, SQL bytes, allowed methods) belong to the guard so that violations map to their own reject reasons (§5.5) instead of `RESPONSE_INVALID`.

```rust
#[derive(Serialize, Deserialize, JsonSchema)] #[serde(deny_unknown_fields)]
pub struct ParamSpec { pub name: Ident, pub pg_type: PgType }   // PgType: int4 int8 numeric float8 text varchar char uuid date timestamp timestamptz bool jsonb

pub struct IndexColumn { pub expr: String /* ≤200 */, #[serde(default)] pub opclass: Opclass,
                         #[serde(default)] pub order: SortOrder, pub nulls: Option<NullsOrder> }
pub struct IndexSpec   { pub name: Ident,                     // echoed only; the validator assigns px_1…
                         pub table: Ident, pub method: IndexMethod,   // btree gin brin gist hash accepted by the type, allowed by the guard: btree gin brin
                         pub columns: Vec<IndexColumn> /* 1..=16 */, #[serde(default)] pub include: Vec<Ident>,
                         pub r#where: Option<String> /* ≤1000 */ }
pub struct Solution    { pub rewritten_sql: String /* 1..=200000 chars */,
                         #[serde(default)] pub new_indexes: Vec<IndexSpec> /* ≤32; the guard enforces 3 */ }  // the complete set added to the ORIGINAL schema
pub struct Limits      { pub max_new_indexes: u32, pub max_sql_bytes: u32, pub statement_timeout_ms: u32 }   // informational echo

pub struct OptimizeRequest {
    pub schema_version: SchemaVersion,           // "1"
    pub request_id: Uuid, pub task_id: String, pub round_id: u64, pub deadline_unix_ms: u64,
    pub dataset_id: String,                      // ghcr.io/maziazi-labs/tera-subnet-sandbox-<family>@sha256:…
    pub ddl: Vec<String>,                        // CREATE TABLE / CREATE INDEX of the original schema (real names)
    pub param_specs: Vec<ParamSpec>,             // parameters appear in the SQL as $1..$n
    pub public_params: Vec<serde_json::Map<String, Value>>,   // 1..=5; the MVP sends 2
    pub result_order: ResultOrder,               // any | ordered
    pub baseline: Solution,                      // the anchor: original query, no new indexes
    pub baseline_plan: Option<Value>,            // EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) of the anchor on public_params[0]
    pub champion: Option<Solution>, pub champion_buffers: Option<u64>,   // optional, always None; wire version 1 compatibility (§7.7)
    pub limits: Limits,
}   // never sent: hidden parameter sets, RESULT_SEED, PUBLIC_SEED
pub struct OptimizeResponse { pub schema_version: SchemaVersion, pub request_id: Uuid, pub task_id: String,
                              pub round_id: u64, pub solution: Solution, pub notes: Option<String> /* ≤500, ignored by scoring */ }
```

Example (abridged):

```json
{ "schema_version": "1", "request_id": "0c0b0a3e-…", "task_id": "gen_tpch_0c0b0a3e4f5a6b7c", "round_id": 1042,
  "deadline_unix_ms": 1797000000000, "dataset_id": "ghcr.io/maziazi-labs/tera-subnet-sandbox-tpch@sha256:ab12…",
  "ddl": ["CREATE TABLE lineitem (l_orderkey bigint, … PRIMARY KEY (l_orderkey, l_linenumber));"],
  "param_specs": [{"name": "qty", "pg_type": "numeric"}, {"name": "since", "pg_type": "date"}],
  "public_params": [{"qty": 280, "since": "1992-06-01"}, {"qty": 255, "since": "1993-02-10"}],
  "result_order": "ordered",
  "baseline": { "rewritten_sql": "SELECT c_name, … HAVING SUM(l_quantity) > $1 … o_orderdate >= $2 …", "new_indexes": [] },
  "champion": null, "champion_buffers": null,
  "limits": { "max_new_indexes": 3, "max_sql_bytes": 32768, "statement_timeout_ms": 5000 } }
```

```json
{ "schema_version": "1", "request_id": "0c0b0a3e-…", "task_id": "gen_tpch_0c0b0a3e4f5a6b7c", "round_id": 1042,
  "solution": { "rewritten_sql": "WITH big AS (SELECT l_orderkey FROM lineitem GROUP BY l_orderkey HAVING SUM(l_quantity) > $1) SELECT …",
                "new_indexes": [{ "name": "ix_1", "table": "orders", "method": "btree",
                                  "columns": [{"expr": "o_orderdate"}], "include": ["o_custkey", "o_totalprice"], "where": null }] },
  "notes": "semi-join on pre-aggregated lineitem + covering index" }
```

The validator parses the SQL with its `$n` placeholders, renders a typed literal for every parameter through the parse tree (§8.3), and never concatenates strings.

### 5.4 Customer job path

Deferred (§14). The MVP has no `/v1/jobs` endpoint and no customer-facing models.

### 5.5 Error codes

HTTP-level (returned by the miner):

| HTTP | Code | Retryable | Meaning |
| --- | --- | --- | --- |
| 400 | `BAD_REQUEST` | no | unparsable JSON |
| 401 | `AUTH_MALFORMED` | no | missing or invalid `X-Bittensor-*` headers (`MalformedAuth`) |
| 401 | `AUTH_WRONG_RECEIVER` | no | signed for another hotkey (`WrongReceiver`) |
| 401 | `AUTH_STALE` | yes (new nonce) | outside the 10 s past / 2 s future window (`StaleRequest`) |
| 401 | `AUTH_REPLAYED` | no | `(hotkey, nonce)` already accepted (`ReplayedRequest`) |
| 401 | `AUTH_BAD_SIGNATURE` | no | signature, scheme, or unknown sender (`BadSignature`) |
| 403 | `CALLER_NOT_PERMITTED` | no | authenticated but not a validator with permit and stake |
| 413 | `PAYLOAD_TOO_LARGE` | no | > 256 KiB |
| 415 | `UNSUPPORTED_MEDIA_TYPE` | no | |
| 422 | `SCHEMA_INVALID` | no | validation failed; `details.errors` lists fields |
| 422 | `SCHEMA_VERSION_UNSUPPORTED` | no | |
| 429 | `RATE_LIMITED` | yes | `Retry-After` header |
| 500 | `INTERNAL` | maybe | |
| 503 | `BUSY` | yes | miner at `MINER_MAX_CONCURRENCY` |
| 503 | `SIDECAR_UNAVAILABLE` | yes | the miner's sidecar is down; authentication cannot run |

Evaluation outcomes. They are stored in the round record as `reject_reason` (`None` = accepted). Every reason below except `SANDBOX_FAILURE` and `NO_IMPROVEMENT` sets `G=0`. `SANDBOX_FAILURE` means the candidate is not scored this round (§8.7).

| `reject_reason` | Stage | Fault |
| --- | --- | --- |
| `MINER_UNREACHABLE`, `MINER_TIMEOUT`, `MINER_HTTP_ERROR` | collect | miner |
| `RESPONSE_INVALID` | collect (schema failure, `task_id`/`round_id` mismatch, or response over 256 KiB) | miner |
| `SQL_PARSE_ERROR`, `SQL_NOT_ALLOWED`, `SQL_FORBIDDEN_FUNCTION`, `SQL_MULTI_STATEMENT`, `SQL_TOO_LARGE`, `PARAM_SIGNATURE_MISMATCH` | static guard | miner |
| `INDEX_NOT_ALLOWED`, `INDEX_LIMIT_EXCEEDED` | static guard | miner |
| `INDEX_BUILD_FAILED` | index build (error or builder timeout) | miner |
| `INDEX_SIZE_HARD_CAP` | after build (`index_ratio > 1.0`) | miner |
| `RESULT_MISMATCH` | equivalence on any parameter set or either dataset instance | miner |
| `EXEC_TIMEOUT`, `EXEC_ERROR` | execution of a miner statement | miner |
| `MAINTAINABILITY_FAIL` | maintainability gate | miner |
| `UNSTABLE_MEASUREMENT` | measurement did not repeat within `STABILITY_TOL` after retries | miner |
| `SANDBOX_FAILURE` | infrastructure | **validator**; retried, not scored |
| `NO_IMPROVEMENT` | scoring | informational (`G=1`, `I=0`) |

`ANON_UDF_UNSUPPORTED` is an anonymizer CLI error, not a reject reason. `NO_ELIGIBLE` is a log event (§7.6) and `TASK_GENERATION_FAILED` is a round-level log event (§10.4); neither is a reject reason.

### 5.6 Sidecar protocol (decision D16)

The sidecar is the only Python process. It holds the wallet and calls the Bittensor SDK. It contains **no scoring, guard, or policy logic**: it answers five commands and nothing else.

- **Transport:** a Unix domain socket `$PGFIN_RUNTIME_DIR/sidecar.sock` in a directory of mode 0700, socket mode 0600. JSON Lines: one JSON object per line, UTF-8, maximum 1 MiB per line. One request in flight per connection; the Rust client keeps a small pool.
- **Lifecycle:** the Rust binary spawns the sidecar as a child process (`python -m tera_sidecar --socket …`), waits for `ping`, restarts it with back-off when it exits, and kills it on shutdown so no orphan survives. Wallet password only through `BT_WALLET_PASSWORD_FILE`.
- **Envelope:** request `{"v":1,"id":<u64>,"cmd":"…","args":{…}}`; success `{"v":1,"id":…,"ok":true,"result":{…}}`; failure `{"v":1,"id":…,"ok":false,"error":{"code":"…","message":"…"}}`. Command timeouts: 30 s, `set_weights` 120 s.

| Command | `args` | `result` or errors |
| --- | --- | --- |
| `ping` | none | `{sdk_version, network, hotkey_ss58}` |
| `sign_request` | `{method, target, body_b64, receiver_ss58}` | `{headers: {X-Bittensor-…: …}}` from `bt.http_auth.sign` |
| `verify_request` | `{method, target, headers, body_b64}` | `{hotkey_ss58}`; errors `AUTH_MALFORMED`, `AUTH_WRONG_RECEIVER`, `AUTH_STALE`, `AUTH_REPLAYED`, `AUTH_BAD_SIGNATURE` (from `bt.http_auth.verify`, with `configure_verifier` fed by the last `sync_chain`) |
| `sync_chain` | `{netuid, block_hashes: [u64], trust_metagraph_senders: bool}` | `{block, finalized_block, block_hashes: {"<n>": "0x…"}, neurons: [{uid, hotkey, coldkey, axon: "ip:port"\|null, validator_permit, total_stake}], hyperparameters: {weights_version, min_allowed_weights, commit_reveal_weights_enabled, tempo, weights_rate_limit}, blocks_since_last_weights: {"<uid>": n}}` |
| `set_weights` | `{netuid, uids: [u16], weights: [f64], version_key: u64}` | `{ok, block}` or error `WEIGHTS_REJECTED` with the chain's error code in `message` |

`sync_chain` and `set_weights` use `bt.Subtensor(network=…)` with the network fixed at sidecar start (`--network`, no default). Python code must stay small: the target is about 300 lines excluding tests. Python tests (pytest) cover the golden `btauth_vectors.json` and a fake chain; Rust tests use a `FakeSidecar` that speaks the same protocol, so no Rust test needs Python. `docs/reference/sidecar-protocol.schema.json` (generated) is validated by both test suites.

### 5.7 Data contracts for the web portal

Both files are produced by `cargo xtask` or the empirical harness and committed by the pipeline's `data` job; the web build only reads them.

- `benchmarks/results.json`: `{schema_version, generated_at, image_digest, arch, postgres_version, tasks: [{task_id, anchor: {buffers, cost, sql}, best: {sql, indexes: [ddl], buffers, cost, equivalent_on: {param_sets, instances}}, arms: [{arm: "one_shot_llm"|"agent_loop"|"miners_best_of_n", n, pct_equivalent, median_reduction, p90_reduction, cost_usd}]}]}`. The page label is "Reference Benchmark (PostgreSQL 16 sandbox)" with a link to the run script.
- `benchmarks/network.json`: `{schema_version, network: "test", netuid, taostats_url, snapshot_block, snapshot_at, hyperparameters: {commit_reveal_weights_enabled, tempo, max_allowed_uids, yuma: "v2"}, ghcr_image, release_tag, neurons_count}`. The `/network` page shows this snapshot with the label `[TESTNET SNAPSHOT]` when the live fetch fails.

---

## 6. Interface contracts

Rust signatures below are the contract. Traits exist only at the boundaries that have a second implementation or a test double: `Sidecar`, `Executor`, `Sandbox`, `ChainReader`, `OptimizerStrategy`. Everything else is a plain function or struct. Scoring functions are **pure** (no I/O, no clock, no randomness) and use the `libm` crate for `exp` and `pow`, so results are bit-identical on every platform and do not depend on the host's C library (consensus-relevant; `[A]`, the effect on cross-platform agreement is tested in S6-i).

### 6.1 Types (`tera-core`)

```rust
pub enum RejectReason {   // exactly the values of the §5.5 evaluation table, serialised in SCREAMING_SNAKE_CASE
    MinerUnreachable, MinerTimeout, MinerHttpError, ResponseInvalid,
    SqlParseError, SqlNotAllowed, SqlForbiddenFunction, SqlMultiStatement, SqlTooLarge, ParamSignatureMismatch,
    IndexNotAllowed, IndexLimitExceeded, IndexBuildFailed, IndexSizeHardCap,
    ResultMismatch, ExecTimeout, ExecError, MaintainabilityFail, UnstableMeasurement, SandboxFailure, NoImprovement,
}
pub struct BufferCounts { pub shared_hit: u64, pub shared_read: u64, pub temp_read: u64, pub temp_written: u64 }
impl BufferCounts { pub fn total(&self) -> u64 }
pub struct SetMeasurement { pub buffers: BufferCounts, pub planner_total_cost: f64, pub plan_json: Value, pub stable: bool }
pub struct Measurement {              // aggregate over the three measured sets (§8.4 step 6)
    pub r: u64, pub c: f64,           // medians over sets
    pub per_set: Vec<SetMeasurement>, pub plan_shape_hash: String,
    pub new_index_bytes: u64, pub base_table_bytes: u64, pub index_ratio: f64,   // 0.0 when no new index
    pub wall_ms: f64,                 // informational, never scored
}
pub struct ParamDomain { pub name: String, pub kind: DomainKind, pub spec: toml::Table }   // choice | int_range | date_range | date_window | text_template
pub struct ColumnSpec { pub kind: ColumnKind, pub round_digits: Option<u8> }               // int numeric text date timestamp bool
pub struct TaskSpec { pub task_id: String, pub family: ImageFamily, pub draw_index: u32, pub dataset_id: String, pub ddl: Vec<String>, pub query: String,
    pub param_specs: Vec<ParamSpec>, pub param_domains: Vec<ParamDomain>, pub result_order: ResultOrder,
    pub columns: Vec<ColumnSpec>, pub min_result_rows: u32, pub statement_timeout_ms: u32, pub allowed_functions: BTreeSet<String>,
    pub template_id: String, pub inefficiency: String }                                      // generated by §10.4
pub struct MinerIdentity { pub uid: u16, pub hotkey: String, pub coldkey: String }
pub struct EvalResult { pub miner: MinerIdentity, pub reject_reason: Option<RejectReason>, pub solution: Option<Solution>,
    pub canonical_hash: Option<String>, pub node_count: Option<u32>, pub measurement: Option<Measurement> }
pub struct ScoredEntry { pub result: EvalResult, pub gate_ok: bool, pub i: f64, pub d: f64, pub e: f64 }
pub struct RoundRecord { pub round_id: u64, pub task_id: String, pub draw_index: u32, pub public_seed_hex: String, pub result_seed_hex: String,
    pub task_lock_digest: String, pub sandbox_image_digest: String, pub arch: String, pub anchor: Measurement,
    pub entries: Vec<ScoredEntry>, pub weights: BTreeMap<String, f64>, pub submitted: Option<WeightSubmitResult> }
pub struct WeightSubmitResult { pub ok: bool, pub block: Option<u64>, pub error_code: Option<String> }
pub struct MinerFailure { pub reason: RejectReason, pub detail: String }   // returned by MinerClient
```

### 6.2 Sidecar client and caller policy (`tera-sidecar-client`, `tera-miner`)

```rust
#[async_trait] pub trait Sidecar: Send + Sync {          // implemented by UdsSidecar (production) and FakeSidecar (tests)
    async fn ping(&self) -> Result<Ping, SidecarError>;
    async fn sign_request(&self, method: &str, target: &str, body: &[u8], receiver_ss58: &str) -> Result<HeaderMap, SidecarError>;
    async fn verify_request(&self, method: &str, target: &str, headers: &HeaderMap, body: &[u8]) -> Result<String /*hotkey*/, AuthError>;
    async fn sync_chain(&self, req: SyncRequest) -> Result<ChainSnapshot, SidecarError>;
    async fn set_weights(&self, netuid: u16, uids: &[u16], weights: &[f64], version_key: u64) -> Result<SetWeightsOk, SidecarError>;
}
pub fn allow_caller(snapshot: &ChainSnapshot, hotkey: &str, min_stake: u64) -> bool;   // validator_permit && total_stake >= min_stake
```

`AuthError` maps one to one to the 401 codes of §5.5. `UdsSidecar` supervises the child process (§5.6). `PGFIN_MIN_VALIDATOR_STAKE` defaults to 0 on `test`; a validator permit is always required; the real testnet threshold is `[U]` unverified-live.

### 6.3 SQL analysis (`tera-sql`, one parser: `pg_query`, decision D17)

```rust
pub struct GuardResult { pub ok: bool, pub reason: Option<RejectReason>, pub detail: Option<String>,
                         pub node_count: u32, pub tables: BTreeSet<String> }
pub fn check_query(sql: &str, task: &TaskSpec, max_sql_bytes: usize) -> GuardResult;
pub fn check_indexes(specs: &[IndexSpec], query_tables: &BTreeSet<String>, public_params: &[ParamSet], task: &TaskSpec) -> Vec<GuardResult>;
pub fn render_index_ddl(spec: &IndexSpec, assigned_name: &str) -> String;          // the validator assigns px_1…; miner text never reaches PostgreSQL unparsed
pub fn render_with_params(sql: &str, params: &ParamSet, specs: &[ParamSpec]) -> Result<String, RenderError>;  // typed literals through the parse tree
pub fn canonical_hash(sql: &str) -> Result<String, SqlError>;                      // §9.5
pub fn gate(sql: &str, l0: u32) -> GateResult;                                     // §9.3 maintainability gate
pub fn plan_shape_hash(plan: &Value, index_specs: &HashMap<String, IndexSpec>) -> String;   // §8.6
```

**Why one parser.** `pg_query` links PostgreSQL's own parser (libpg_query), so for the dialect it is exact by construction (benchmark `LucaCappelletti94/sql_ast_benchmark`, 2026: reference bindings are exact on their home dialect `[R]`). A second parser would add dependencies and a conflict rule without adding that exactness. The crate version pinned in §2.1 is 18.1.0, which embeds the **PostgreSQL 18** grammar (the README states that its fingerprint defaults follow Postgres 18 `[D]`), whereas the sandbox runs 16. Consequences: syntax that exists only in 17 or 18 can pass the guard and then fail in the PostgreSQL 16 sandbox, which is a miner fault (`EXEC_ERROR`) and harmless; syntax removed after 16 is the opposite risk and is not known to affect any task query (all five parse on 16.16, §16). The runtime layers (`reader` role, read-only transactions, `statement_timeout`, `--network=none`) remain mandatory, so a parser blind spot is not a single point of failure.

**Query rules** (fail-closed, on the protobuf tree from `pg_query::parse`):

1. Parse the SQL (comments are handled by the lexer). Any parse error → `SQL_PARSE_ERROR`; more than one statement → `SQL_MULTI_STATEMENT`; the single statement must be a `SelectStmt` (a set operation is a `SelectStmt`), otherwise `SQL_NOT_ALLOWED`.
2. Reject `SELECT INTO`, locking clauses (`FOR UPDATE/SHARE`), `WITH RECURSIVE`, and any CTE whose body is not a `SelectStmt` (data-modifying CTE) → `SQL_NOT_ALLOWED`.
3. Tables: every `RangeVar` must name either a table of the task schema (no schema qualifier, or `public`) or a CTE defined by the statement's own `WithClause`; a CTE body is checked by the same rules, recursively. Anything else (including `pg_catalog` objects such as `pg_shadow`) → `SQL_NOT_ALLOWED`. Function calls in `FROM` (`RangeFunction`) → `SQL_FORBIDDEN_FUNCTION`.
4. Functions: every `FuncCall` name, taken from the parsed identifier list, must be in `BASE_FUNCTIONS ∪ task.allowed_functions`; the qualifier may be absent or `pg_catalog`, nothing else. `BASE_FUNCTIONS` = `count sum min max avg coalesce nullif lower upper extract date_trunc round abs greatest least length substring row_number rank dense_rank`. The lexer decodes `U&"…"` escapes and folds case before the name is compared `[U]` (unverified-local; corpus entries `U&escape ident`, `quoted "pg_sleep"` test it). Set-returning functions are not on the list.
5. Anti-hardcoding: a `VALUES` list over 20 rows → `SQL_NOT_ALLOWED`; the statement must reference at least one task table, counted transitively through subqueries and CTEs, so `FROM (subquery) AS alias` and a CTE over a task table satisfy the rule, while a statement whose every leaf `RangeVar` is not a task table is rejected.
6. Parameters: `ParamRef` numbers must satisfy `1 ≤ n ≤ len(param_specs)`, else `PARAM_SIGNATURE_MISMATCH`. A candidate may leave a parameter unused.
7. Size: more than `max_sql_bytes` (32,768, UTF-8) → `SQL_TOO_LARGE`. Non-ASCII identifiers are rejected.

**Index rules** (one result per spec; more than 3 specs → `INDEX_LIMIT_EXCEEDED` before any sandbox is opened):

| Method | Column types | `opclass` | `include`, `order`, `nulls` |
| --- | --- | --- | --- |
| `btree` | int/numeric/float/text/varchar/char/uuid/date/timestamp/timestamptz/bool | `""`, or `text_pattern_ops` on text/varchar | allowed; INCLUDE ≤ 4 columns |
| `gin` | `jsonb` with `jsonb_ops` or `jsonb_path_ops`; text/varchar with `gin_trgm_ops` | required | rejected |
| `brin` | int/numeric/date/timestamp/timestamptz | `""` | rejected |
| `gist`, `hash` | — | — | always `INDEX_NOT_ALLOWED` |

- Key expression: a plain column of the named table; `lower(col)` on text/varchar; `date_trunc('day', col)` on `timestamp` only (the `timestamptz` form is STABLE, so index creation would fail). Anything else → `INDEX_NOT_ALLOWED`. At most 4 key columns. The table must appear in the candidate query.
- `where`: parsed with `pg_query` as `SELECT 1 FROM t WHERE <where>`; only boolean combinations (`AND`, `OR`, `NOT`) of comparisons between a column and a literal, `IS [NOT] NULL`, `IN (literals)`, `BETWEEN`; no function calls, no subqueries. A literal equal to any value in `public_params` → `INDEX_NOT_ALLOWED` (partial-index overfit guard, §8.4).
- The validator renames every index to `px_<n>`, so name collisions cannot happen.

### 6.4 Anonymizer (`tera-sql::anonymize`, CLI `tera-finops anonymize`)

```rust
pub struct TokenMap { /* salt, schemas, tables, columns, aliases, ctes, indexes — never leaves the machine */ }
pub struct AnonymizedBundle { pub ddl: Vec<String>, pub query: String, pub param_specs: Vec<ParamSpec>,
                              pub local_params: Vec<ParamSet> /* real literal values, local only */, pub mapping: TokenMap }
pub fn anonymize(ddl: &[String], query: &str, salt: &[u8]) -> Result<AnonymizedBundle, AnonError>;
pub fn deanonymize_sql(sql: &str, mapping: &TokenMap) -> Result<String, AnonError>;
pub fn deanonymize_index(spec: &IndexSpec, mapping: &TokenMap) -> Result<String, AnonError>;   // CREATE INDEX CONCURRENTLY …
```

Implementation: parse with `pg_query`, rewrite identifiers and replace constants in the protobuf tree, then `pg_query::deparse`. `pg_query::normalize` and `fingerprint` are **not** the anonymizer or the canonical hash: `normalize` returns text without the values, and `fingerprint` ignores constants (and by default substitutes aliases for relation names), so it would merge `> 5` with `> 6` `[D]`. Invariants: `canonical_hash(deanonymize(anonymize(x))) == canonical_hash(x)`; deterministic for one salt; the output contains no original identifier, comment, or literal (fixture `tests/golden/anonymizer_cases.json`). The CLI is not called by any round.

### 6.5 Sandbox and evaluator (`tera-sandbox`, `tera-validator`)

```rust
#[async_trait] pub trait Executor: Send + Sync {                  // DockerExecExecutor (production), SqliteExecutor (unit-test double)
    async fn rows(&self, sql: &str, database: &str) -> Result<Vec<Vec<Option<String>>>, ExecError>;   // raw text cells
    async fn explain(&self, sql: &str, database: &str) -> Result<Value, ExecError>;   // EXPLAIN (ANALYZE, BUFFERS, TIMING OFF, FORMAT JSON), top plan node
    async fn ddl(&self, sql: &str, database: &str) -> Result<(), ExecError>;          // builder role only
}
#[async_trait] pub trait Sandbox: Send + Sync { async fn open(&self, task: &TaskSpec) -> Result<Box<dyn SandboxSession>, SandboxFailure>; }   // fresh container per call (§8.1)
pub trait SandboxSession: Send { fn executor(&self) -> &dyn Executor; async fn relation_sizes(&mut self, indexes: &[String], tables: &[String]) -> Result<(u64, u64), ExecError>; async fn close(self: Box<Self>); }
pub fn results_equal(a: &[Row], b: &[Row], columns: &[ColumnSpec], order: ResultOrder) -> bool;     // §8.4 step 5; shared by every executor
pub struct Evaluator { /* owns the pipeline of §8.4; the only module that sequences guard → gate → sandbox */ }
impl Evaluator {
    pub async fn measure_anchor(&self, task: &TaskSpec, sets: &ParamSets) -> Result<(Measurement, AnchorRows), SandboxFailure>;
    pub async fn evaluate_candidate(&self, task: &TaskSpec, solution: &Solution, miner: &MinerIdentity,
                                    sets: &ParamSets, anchor: &Measurement, rows: &AnchorRows) -> EvalResult;
}
```

`ParamSets` = `public` (2, from `PUBLIC_SEED`, `set_index` 0 and 1), `hidden` (4, from `RESULT_SEED`, `set_index` 0 to 3). There are no verify sets (the champion is removed, §7.7). `AnchorRows` caches the anchor's rows per `(database, parameter set)` for the round. The container is driven with `tokio::process` and the `docker` CLI, as in the verified recipe (§8.1).

### 6.6 Validator and miner

```rust
#[async_trait] pub trait ChainReader: Send + Sync {                // backed by Sidecar::sync_chain (§5.6)
    async fn snapshot(&self, netuid: u16, block_hashes: &[u64]) -> Result<ChainSnapshot, SidecarError>;
}
pub struct MinerClient { /* reqwest, signing through Sidecar */ }
impl MinerClient { pub async fn optimize(&self, ep: &MinerEndpoint, req: &OptimizeRequest) -> Result<OptimizeResponse, MinerFailure>; }
pub struct WeightSetter { /* Sidecar, ChainReader, SCORING_VERSION */ }
impl WeightSetter { pub async fn assert_ready(&self) -> Result<(), ReadyError>; pub async fn submit(&self, w: &BTreeMap<String, f64>) -> WeightSubmitResult; }
#[async_trait] pub trait OptimizerStrategy: Send + Sync { async fn propose(&self, req: &OptimizeRequest) -> Result<Solution, StrategyError>; }
```

**`MinerClient` rules (SSRF and resource safety).** The endpoint comes from the metagraph and is controlled by the miner, so: parse `ip:port` with `std::net`; reject loopback, private, link-local, multicast, unspecified, and CGNAT addresses unless `PGFIN_ALLOW_PRIVATE_MINERS=1` (local development only); no redirects; stream the response and abort above 256 KiB; the total timeout is the time left until `deadline_block`; sign a fresh nonce for every attempt through the sidecar; connection errors map to `MINER_UNREACHABLE`, timeouts to `MINER_TIMEOUT`, non-2xx to `MINER_HTTP_ERROR`.

**`WeightSetter` rules.** `assert_ready()` fails when the network is not `local` and `commit_reveal_weights_enabled` is false, when the hotkey has no validator permit, or when the chain's `weights_version` is higher than the local `SCORING_VERSION` (the validator is outdated and the chain would reject its weights). `submit()` maps hotkeys to current UIDs from a fresh snapshot, builds the vector (§7.6), skips the call when the vector is empty or fewer than `weights_rate_limit` blocks have passed since the last update, passes `version_key = SCORING_VERSION`, and returns `WeightSubmitResult`; a failure is logged and retried in the next round.

### 6.7 Scoring (`tera-scoring`, pure)

```rust
pub fn x_penalty(index_ratio: f64) -> f64;
pub fn p_penalty(l_over_l0: f64) -> f64;
pub fn raw_score(gate_ok: bool, r0: u64, r: u64, c0: f64, c: f64, index_ratio: f64, l0: u32, node_count: u32) -> Result<f64, ScoreError>;   // I
pub fn dedup(entries: &mut [ScoredEntry], result_seed: &[u8; 16]);                                                          // sets D and E (§7.5)
pub fn round_weights(scores: &BTreeMap<String, f64>, n_miners: usize) -> BTreeMap<String, f64>;                              // top fraction of one ranking (§7.6)
pub fn ema_update(prev: &BTreeMap<String, f64>, new: &BTreeMap<String, f64>, eta: f64, touched: &BTreeSet<String>) -> BTreeMap<String, f64>;   // one EMA per hotkey (§7.6)
pub fn weight_vector(w: &BTreeMap<String, f64>, min_allowed_weights: usize) -> BTreeMap<String, f64>;
```

Maps are keyed by **hotkey**, not UID, so a recycled UID inherits nothing (§7.6). `BTreeMap` is used everywhere so iteration order is deterministic.

### 6.8 Miner strategies

- `echo`: returns the baseline unchanged (valid, scores `NO_IMPROVEMENT`); used by the walking skeleton (CM-05).
- `llm_loop` (Rust, `reqwest`): provider-agnostic reference.
  1. Cache: results are stored per `(task_id, round_id)`, so every validator that asks receives the same `Solution` (§3.3).
  2. Loop (at most `MINER_MAX_ITERATIONS = 6`; stop at `MINER_BUDGET_S = 480` or after 2 iterations without improvement): prompt the model with the DDL, anchor query, anchor plan, and the rules of §6.3; pass the proposal through the shared guard (`tera-sql`); run it on a local PostgreSQL container started from `dataset_id` for equivalence on the public sets and for `EXPLAIN (ANALYZE, BUFFERS)`; feed the numbers back.
  3. Return the best equivalent proposal, or the baseline when none is equivalent.
  4. Model and credentials come from the environment (§6.9); `MAX_TOKENS_PER_REQUEST` bounds cost. The prompt and loop are the operator's competitive edge; this document fixes the interface and the safe fallback.
- `external`: runs a command named by `PGFIN_STRATEGY_CMD` as a subprocess; the `OptimizeRequest` JSON goes to its stdin and a `Solution` JSON is read from its stdout, with a timeout of `MINER_BUDGET_S`. This lets an operator write a strategy in any language (Python included) without touching the Rust service.
- The empirical arms (§13.3): arm 1 = one model call, arm 2 = the `llm_loop` strategy, arm 3 = several miners running arm-2 strategies.

### 6.9 Configuration, entry points, dependencies

| Variable | Used by | Meaning |
| --- | --- | --- |
| `PGFIN_NETWORK` | both | `test`, `finney`, or `local`; **no default** (startup fails without it) |
| `PGFIN_NETUID` | both | subnet id |
| `PGFIN_WALLET_NAME`, `PGFIN_HOTKEY`, `PGFIN_WALLET_PATH` | both, passed to the sidecar | wallet location; password only through `BT_WALLET_PASSWORD_FILE` |
| `PGFIN_RUNTIME_DIR` | both | directory of the sidecar socket (mode 0700) |
| `PGFIN_BIND`, `PGFIN_PORT` | miner | listen address (default `0.0.0.0:8091`) |
| `PGFIN_STORE_DIR` | validator | round records, EMA state |
| `PGFIN_SANDBOX_IMAGE` | validator | image reference pinned by digest |
| `PGFIN_ALLOW_PRIVATE_MINERS` | validator | `1` only for local development |
| `PGFIN_MIN_VALIDATOR_STAKE` | miner | default 0 |
| `PGFIN_STRATEGY`, `PGFIN_STRATEGY_CMD` | miner | `echo`, `llm_loop`, or `external` |
| `PGFIN_LLM_MODEL`, `PGFIN_LLM_API_KEY_FILE` | miner | `llm_loop` |

Entry points: `tera-validator`, `tera-miner`, `tera-finops` (binaries of the workspace), `python -m tera_sidecar`. Build: `cargo build --release --workspace`; `pg_query` compiles the PostgreSQL parser from C, so the build needs a C toolchain (`clang` or `gcc`) and possibly `protoc` `[U]` unverified-local; CI builds on the hosted `ubuntu-24.04` runner so users never compile (§12.7). The sandbox uses the `psql` client inside the container through `docker exec`, so no PostgreSQL driver is a dependency.

---

### 6.10 Contracts added by the v3 review (2026-12-12)

The review of 2026-12-12 (`egm-review/v3/`, local) found these signatures missing. They are part of the contract from CM-03 on.

```rust
// crates/tera-tasks
pub fn generate_task(public_seed: &[u8; 16], draw_index: u32) -> TaskSpec;                   // §10.4, pure
pub fn sample_sets(spec: &TaskSpec, tag: SeedTag, seed32raw: &[u8; 32], set_index: u32) -> ParamSet;   // §8.3, pure
pub fn read_lock(path: &Path) -> Result<FamilyLock, LockError>;                              // crates/tera-tasks/lock.json, one entry per family
pub fn write_lock(path: &Path, lock: &FamilyLock) -> Result<(), LockError>;                  // atomic: <path>.tmp, fsync, rename

// crates/tera-validator
pub fn derive_result_seed(chain: &dyn ChainReader, round_id: u64) -> Result<[u8; 16], SeedNotAvailable>;   // §3.1; SeedNotAvailable until deadline_block is final
impl RoundRunner {
    pub async fn run(&self, round_id: u64) -> Result<RoundRecord, RoundError>;                // a validator that starts after deadline_block records late_start = true and submits no weights for that round
}
impl Store {                                                                                 // PGFIN_STORE_DIR
    pub fn round_path(&self, round_id: u64) -> PathBuf;                                       // rounds/<round_id>.json
    pub fn ema_path(&self) -> PathBuf;                                                        // ema.json: W[hotkey] and last_update_round
    pub fn write_atomic(&self, path: &Path, bytes: &[u8]) -> Result<(), StoreError>;          // tmp, fsync, rename; a torn file is never read
}
```

**EMA state.** `W[hotkey]` is one map in `ema.json` and is loaded at start. A missing file starts every hotkey at 0 and writes `ema_cold_start = true` into the next `RoundRecord`; a restart with the file present continues the series (R-12). There is no per-tier state and no champion state (S7-i, S7-l).

## 7. Scoring specification

### 7.1 Definitions

- **Anchor.** The original task: the original query on the original schema with no new indexes. All scores are measured against the anchor (D11). The anchor is measured by the validator in the same image and settings as candidates, at the start of the evaluation window, and is never miner-supplied.
- `R0`, `C0`: anchor Buffer I/O and planner cost. `R`, `C`: candidate values. Both are **medians over the three measured parameter sets** (`public[0]`, `hidden[0]`, `hidden[1]`, §8.4). Per set, `R` = `BufferCounts.total` of the **top plan node** (hit + read + temp read + temp written) `[D]` (upper-node counts include children); planning buffers are excluded. `C` = `Total Cost` of the top node.
- `L`, `L0`: node counts of the canonical candidate and anchor queries (§6.3). `L0` is the node count of the generated anchor query, measured every round (§8.4, §10.4); it is not stored in `lock.json`.
- `index_ratio` = `Σ pg_relation_size(new indexes in database main) / Σ pg_relation_size(distinct tables that received a new index)`. It is `0.0` when the candidate adds no index (no division).
- `new_indexes` is the **complete** set added to the original schema, at most 3.
- `G ∈ {0,1}`: 1 iff the static guard passes, the maintainability gate passes, results are equal on all parameter sets and both dataset instances, no miner statement timed out or failed, every measured set is stable, and `index_ratio ≤ 1.0`. `G` is computed by the evaluator and passed to `raw_score` as `gate_ok`.
- Anchor validity: `raw_score` returns `ScoreError` when `R0 < MIN_R0`, `C0 ≤ 0`, `L0 ≤ 0`, or any input is NaN or negative. `MIN_R0` is checked when the anchor of the round is measured (§8.4, §10.4).

### 7.2 Raw score

```
I = G · ( 0.75·max(0,(R0−R)/R0) + 0.25·max(0,(C0−C)/C0) ) · X · P
X = exp(−0.5 · max(0, index_ratio − 0.25))
P = exp(−0.25 · max(0, L/L0 − 3))
```

### 7.3 Golden values (`tests/golden/scoring_golden.json`) `[V]` (`tooling/prototypes/bittensor/golden.py`)

| Case | R0 | R | C0 | C | ratio | L/L0 | X | P | I (formula, ungated) | I (with hard cap) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A honest | 1,000,000 | 250,000 | 2.0e6 | 1.2e6 | 0.10 | 2 | 1.0 | 1.0 | 0.662500 | 0.662500 |
| B heavy index + bloat | 1,000,000 | 250,000 | 2.0e6 | 1.2e6 | 0.60 | 5 | 0.839457 | 0.606531 | 0.337316 | 0.337316 |
| C spammer | 1,000,000 | 100,000 | 2.0e6 | 1.0e6 | 2.0 | 2 | 0.416862 | 1.0 | 0.333490 | **0** (ratio > 1.0) |
| D compact honest | 1,000,000 | 400,000 | 2.0e6 | 1.6e6 | 0.10 | 2 | 1.0 | 1.0 | 0.500000 | 0.500000 |
| E no gain | 1,000,000 | 1,200,000 | 2.0e6 | 2.2e6 | 0.10 | 2 | 1.0 | 1.0 | 0.0 | 0.0 |
| F honest, 40 % R cut, no cost cut | 1,000,000 | 600,000 | 2.0e6 | 2.0e6 | 0.10 | 2 | 1.0 | 1.0 | 0.300000 | 0.300000 |
| G capped spammer | 1,000,000 | 100,000 | 2.0e6 | 1.0e6 | 1.0 | 2 | 0.687289 | 1.0 | 0.549831 | 0.549831 |

`raw_score(gate_ok=True, index_ratio=2.0, …)` returns the ungated value 0.333490; the hard cap lives in the evaluator's `G`, so S2-b asserts `reject_reason == INDEX_SIZE_HARD_CAP` and `I = 0` for the entry, not for the bare function.

`X(0.25)=1`, `X(0.5)=0.882497`, `X(1.0)=0.687289`, `X(2.0)=0.416862`, `X(4.0)=0.153355`. `P(3)=1`, `P(4)=0.778801`, `P(6)=0.472367`, `P(10)=0.173774`.

Property tests (`proptest`): `0 ≤ I ≤ 1`; `G=0 ⇒ I=0`; `I` is non-increasing in `R`, `C`, `index_ratio`, and `L`; `R ≥ R0 ∧ C ≥ C0 ⇒ I = 0`; invalid anchors return an error.

### 7.4 What the hard cap does and does not do (C-06)

Case C (ratio 2.0) scores 0.333 without the cap, above case F (an honest 40 % R cut and no cost cut, 0.300); the spammer beats that honest miner unless the cost cut exceeds about 13.4 % (`(0.333490 − 0.30)/0.25`). The cap `index_ratio > 1.0 ⇒ G=0` removes ratios above 1.0. It does **not** remove the region between 0.25 and 1.0: case G (ratio 1.0, 90 % R cut, 50 % cost cut) scores 0.549831, above case D (0.5). The cap also creates a cliff at 1.0 (X ≈ 0.69 to 0). The soft penalty shapes that region and the 3-index limit bounds it. Residual risk: R-14.

### 7.5 De-duplication (`D`, `E`) — decisions D3 and D4

Input: scored entries of one round.

1. **Participants.** Only entries with `G=1` take part. `G=0` entries have `I=0` and are ignored.
2. **Clusters** are the connected components (union-find) of the graph whose edges join entries with the same `canonical_hash`, the same `plan_shape_hash`, or the same `coldkey`.
3. **Order inside a cluster:** ascending `blake2b(RESULT_SEED ‖ hotkey_public_key_32_bytes)` with a 16-byte digest; ties (practically impossible) break on the SS58 string. `RESULT_SEED` is unknown to miners until after they answer, and every validator derives the same value.
4. **Factor:** rank 1 gets `D = 1.0`; rank `r > 1` gets `D = 0.1 / r`. `E = I · D`.

There is no champion copy filter and no plateau rule; `D` depends only on the round's entries and `RESULT_SEED` (S7-i).

Bound `[V]`: with `n` identical hotkeys the total of `D` is `1 + 0.1·Σ_{r=2..n}(1/r)`; for `n = 10` it is **1.192897**, so a 10-hotkey Sybil gains at most 19.3 % over one hotkey before normalisation. Example: three identical solutions with `I = 0.6` earn `E = 0.6, 0.03, 0.02`.

Known limitations (accepted, R-13):

- Inside a cluster, rank follows the lottery, not `I`: the best solution of a coldkey cluster can land at rank 5 with `D = 0.02`.
- Independent operators who converge on the same plan shape (for example the obvious covering index for Q18) are clustered and share a lottery.
- An operator with `s` hotkeys in a cluster of `M` other miners holds `s` lottery tickets; the probability of taking the `D = 1` slot is `s/(M+s)`: 0.71 for `s=10, M=4`, against 0.20 for `s=1`. A cheaper alternative (one ticket per coldkey) is recorded in §1.5 and is not adopted.
- A coldkey can bridge two otherwise unrelated clusters into one (test S4-f documents this).
- Operators with several coldkeys and distinct solutions are not penalised; the registration burn per hotkey is the only cost.

### 7.6 Top fraction, weights, and moving average (decisions D7 and D29)

There is one ranking. The three tiers of the earlier design are removed; the top fraction is taken over all evaluated miners of the round.

After each round:

1. `n` = number of miners evaluated this round (`n ≥ 1`). `s_i = E_i` for miners evaluated; a miner that was queried but failed collection counts as `s_i = 0`; a miner that was not reached because of `MAX_EVAL_PER_ROUND` or `SANDBOX_FAILURE` is left out of the update (its EMA is unchanged).
2. Eligible: `s_i > THETA = 0.05`. `K = max(1, ceil(0.15 · n))`; keep the top `K` eligible entries by `s_i` (ties by hotkey order). Examples: `n=20 → K=3`, `n=14 → 3`, `n=8 → 2`.
3. `w_i = s_i^γ / Σ s_j^γ` over the kept entries, `γ = 2.0` (power-normalisation). Golden with `n = 20`: `E = [0.66, 0.34, 0.10, 0.04]` → `[0.776194, 0.205987, 0.017819]`; the 0.04 entry is below θ.
4. One moving average per hotkey: `W[i] ← (1−η)·W[i] + η·w_i` for every miner in the update, `η = 0.2`; miners in the update with `w_i = 0` decay.
5. If no miner is eligible, skip the update and log `NO_ELIGIBLE`.

`W` is keyed by **hotkey**. When the metagraph shows a different hotkey on a UID, the old hotkey's entry is dropped, so a recycled UID inherits nothing.

**Submitted vector:** entries with `W_i ≥ W_FLOOR = 1e-3`, at most `MAX_WEIGHT_ENTRIES = 64`; if fewer than `min_allowed_weights` entries remain, add the next largest positive `W_i`; if the vector is still shorter, or empty (no miner has ever been eligible), `set_weights` is skipped and the validator logs it. The EMA is never exactly zero, so after a few rounds the vector has more than `K` entries; the cap on non-zero weights applies to the per-round `w`, not to the EMA (S4-d tests the former, S6-g the latter).

The mechanism is power-normalisation over the top fraction of one ranking (S7-k, S7-l).

### 7.7 Champion field (retired; wire compatibility)

The incentive has **no champion**, no copy rule, no plateau rule, and no per-task champion state.

- `OptimizeRequest.champion` and `OptimizeRequest.champion_buffers` stay in wire schema version `"1"` as optional fields that are always `None` (`null` in JSON). They are never populated by the validator, are ignored by scoring, and remain for wire compatibility only (§5.3). The miner's LLM loop receives no champion reference (§6.8).
- The `Champion` type, `RoundRecord.champion_before` and `RoundRecord.champion_after`, the `champions/` store, the champion-update function, and the `verify` parameter sets (`set_index` 4 to 7) are removed. `SCORING_VERSION` is raised by one when code implements this contract (§12.7 V-7).
- `MIN_R0` and `L0` still apply to the anchor of the round (§7.1).

Tests: S7-i (no champion state), S7-j (wire fields optional and empty).

### 7.8 Constants (`crates/tera-scoring/src/constants.rs`; exp and pow only through `libm`; all `[A]` unless stated)

```rust
pub const W_R: f64 = 0.75;            // source
pub const W_C: f64 = 0.25;            // source
pub const X_K: f64 = 0.5;             // source
pub const X_THRESHOLD: f64 = 0.25;    // source
pub const INDEX_RATIO_HARD: f64 = 1.0;   // added (C-06)
pub const P_K: f64 = 0.25;            // source
pub const P_THRESHOLD: f64 = 3.0;     // source
pub const MAX_NEW_INDEXES: usize = 3;
pub const DUP_BASE: f64 = 0.1;        // source
pub const THETA: f64 = 0.05;          // source
pub const TOP_FRACTION: f64 = 0.15;   // source
pub const GAMMA: f64 = 2.0;           // source
pub const ETA: f64 = 0.2;             // source
pub const MIN_R0: u64 = 5000;
pub const STABILITY_TOL: f64 = 0.005;     // relative difference of two measured runs
pub const W_FLOOR: f64 = 1e-3;
pub const MAX_WEIGHT_ENTRIES: usize = 64;
pub const MAX_COMPARE_ROWS: usize = 10_000;
pub const CANDIDATE_BUDGET_S: u64 = 60;
pub const MAX_CONCURRENT_SANDBOXES: usize = 2;
pub const MAX_EVAL_PER_ROUND: usize = 16;
pub const SCORING_VERSION: u64 = 1;       // equals the on-chain weights_version; the implementation of §7.5–§7.7 raises it by one (§12.7 V-7, V-8)
```

`TIER_WEIGHT`, `RATCHET_MIN_GAIN`, and `PLATEAU_TASK_ROUNDS` are removed (D29). `MAX_NEW_INDEXES`, `X_THRESHOLD`, and `INDEX_RATIO_HARD` are the only source of truth for those limits; `OptimizeRequest.limits` merely echoes them.

---

## 8. Sandbox specification

### 8.1 Image and container (decision D14)

**Image.** One image per dataset family, built from `postgres:16` with extensions `pg_trgm` and `btree_gin`, with `PGDATA=/pgdata` **outside** the base image's declared data volume path, data loaded at build time, `default_statistics_target=10000`, `VACUUM (FREEZE, ANALYZE)`, and a clean shutdown. Each image holds two databases with identical schema: `main` and `alt` (different data seed, C-21). Roles `builder` and `reader` are baked in (§8.2). Validators **pull** one published image pinned by digest (`ghcr.io/maziazi-labs/tera-subnet-sandbox-<family>@sha256:…`); a locally built image has a different digest and is for development only `[A]`. The recipe, verified on 2026-12-12 (`tooling/prototypes/sandbox_image/Dockerfile`):

```dockerfile
FROM postgres:16
ENV PGDATA=/pgdata
RUN mkdir -p /pgdata && chown postgres:postgres /pgdata && chmod 700 /pgdata
USER postgres
RUN set -e; B=/usr/lib/postgresql/16/bin; $B/initdb -D /pgdata -A trust >/dev/null; \
    $B/pg_ctl -D /pgdata -o "-c listen_addresses='' -c unix_socket_directories=/tmp -c max_parallel_workers_per_gather=0 -c jit=off -c autovacuum=off" -w start >/dev/null; \
    …load data, set default_statistics_target=10000, VACUUM (FREEZE, ANALYZE)…; \
    $B/pg_ctl -D /pgdata -m fast -w stop >/dev/null
```

**Container, one per candidate:**

```
docker run -d --rm --name <id> --network=none --cpus=1 --memory=1g --memory-swap=1g --pids-limit=256 \
  --cap-drop=ALL --security-opt=no-new-privileges \
  --tmpfs /tmp:rw,size=256m --tmpfs /var/run/postgresql:rw,mode=1777 \
  <image@digest> postgres -c listen_addresses= -c unix_socket_directories=/var/run/postgresql -c <settings of §8.2>
```

- The root filesystem is **writable**: PostgreSQL writes `postmaster.pid`, WAL, and index files, and `--read-only` makes startup fail (`FATAL: could not create lock file "postmaster.pid": Read-only file system`) `[V]`. Writes go to the container layer and vanish with `--rm`; a second container from the same image does not see the first one's index `[V]`.
- Access is `docker exec <id> psql -X -A --csv -d <db> …` over the container's unix socket; no network and no host socket mount, so macOS and Linux behave the same. `DockerExecExecutor` implements `Executor`.
- Measured on one aarch64 Colima host with a 2M-row synthetic table (`tooling/prototypes/sandbox_image/run.py`) `[V]`: build 29.5 s, image 1.22 GB, container ready in 1.26 s then 0.35 s, identical `Hit+Read` (18,752) and cost (43,757.0) in two separate containers, `CREATE INDEX` 0.91 s, container writable layer 189 MB after one index. One table and one query only; not a TPC-H workload.
- Not yet measured: memory pressure at `--memory=1g`, timing at 1 CPU with real tasks, and an x86_64 host (R-15).

### 8.2 PostgreSQL settings and roles

`max_parallel_workers_per_gather=0`, `jit=off`, `autovacuum=off`, `fsync=off`, `timezone=UTC`, `shared_buffers=256MB`, `work_mem=64MB`, `random_page_cost=1.1`, `effective_cache_size=768MB`, `temp_file_limit=1GB`, `lock_timeout=1s`, `idle_in_transaction_session_timeout=10s`, `track_io_timing=off`, `default_statistics_target=10000`. Statistics are computed at build time; at run time `ANALYZE` runs only for tables that receive an expression or partial index (§8.4 step 4). Evidence: §9.7.

Roles: `builder` owns the tables and runs only validator-rendered `CREATE INDEX` and `ANALYZE`, with `statement_timeout=30s`. `reader` has `SELECT` only, no `CREATE`, no `TEMP`, `default_transaction_read_only=on`, and `statement_timeout = clamp(10 × baseline_wall_ms, 5000, 20000)` from the round's anchor measurement (§8.4); during the anchor self-test, before `baseline_wall_ms` is known, the family lock's `statement_timeout_ms` is the cap. Miner SQL runs only as `reader`.

### 8.3 Parameter sets and binding

- Sets are sampled from the generated task's `param_domains` (§10.4) by a deterministic PRNG: **public** sets (2) from `PUBLIC_SEED` at `set_index` 0 and 1, **hidden** sets (4) from `RESULT_SEED` at `set_index` 0 to 3. There are no verify sets (the champion is removed, §7.7). A draw whose anchor result has fewer than `min_result_rows` rows is replaced by the next draw of the same sequence (test S1-i).
- **Generator (consensus-critical, D39).** `seed32 = BLAKE2b-256(tag ‖ seed32raw ‖ task_id ‖ set_index as u32 big-endian)` with `tag` = `pgfin/public/v1` or `pgfin/hidden/v1`; the SplitMix64 state is the first 8 bytes of `seed32`, big-endian; `below(n)` is rejection sampling on `x < 2^64 − (2^64 mod n)` and returns `x mod n`. No `rand` crate. A 16-byte chain seed (`RESULT_SEED`, `PUBLIC_SEED`, §3.1) becomes the 32-byte `seed32raw` through `BLAKE2b-256("pgfin/seed/v1" ‖ seed16)`. Draw order is the TOML order of `param_domains`: `int_range`, `choice` and `date_range` consume one draw, `date_window` two (start, then span), `text_template` one per slot in slot order. The reference is `tooling/prototypes/prng/prng_reference.py` and the frozen vectors are `tests/golden/prng_vectors.json`; CM-06 adds the seed-expansion rows and the hidden `set_index` 0 to 3 rows with the same script before CM-08 records the scaffold commit.
- Public sets are sent to miners (§5.3). Hidden sets, `RESULT_SEED`, and `PUBLIC_SEED` never are.
- Binding: the validator parses the SQL with its `$n` placeholders and renders a typed literal for each parameter through the `pg_query` parse tree (`render_with_params`, §6.3). Strings are never concatenated.
- Task registration requires that a table of all answers cannot fit in a solution (§8.5), so hard-coding every parameter value is not possible.

### 8.4 Evaluation protocol (owned by `crates/tera-validator/src/evaluator.rs`; any failure ⇒ `G=0` with the matching reason)

Memoisation: two candidates with the same `canonical_hash` and the same sorted index-structure hashes in one round share one evaluation result; each keeps its own miner identity.

1. **Guard.** `check_query`, then `check_indexes`; more than 3 indexes → `INDEX_LIMIT_EXCEEDED`. No container exists yet.
2. **Maintainability gate** (§9.3) → `MAINTAINABILITY_FAIL`.
3. **Open a fresh container** from the image (ready within 10 s, else `SANDBOX_FAILURE`).
4. **Build indexes in `main`** as `builder` with validator-assigned names `px_1…`; an error or timeout → `INDEX_BUILD_FAILED`. Run `ANALYZE` (statistics target 10000) on tables that received an expression or partial index. Compute `index_ratio`; `> 1.0` → `INDEX_SIZE_HARD_CAP`. Build the same indexes in `alt`.
5. **Equivalence.** Run the candidate (rendered per set) as `reader` on `main` for the 2 public and 4 hidden sets, and on `alt` for `hidden[0]` and `hidden[1]`: 8 queries. Compare with the cached anchor rows using `results_equal`: same column count (names ignored); cells normalised per `ColumnSpec` (numeric through an exact decimal type (never `f64`) rounded to `round_digits`, default 2; dates and timestamps to ISO; booleans to true/false; `NULL` to `None`); `order="any"` compares multisets, `"ordered"` compares lists; more than `MAX_COMPARE_ROWS` rows is a mismatch. Mismatch → `RESULT_MISMATCH`; timeout → `EXEC_TIMEOUT`; any other error → `EXEC_ERROR`. Equivalence runs **after** the indexes exist, so index-dependent rewrites are not timed out unfairly.
6. **Measure** on `main` over `{public[0], hidden[0], hidden[1]}`: per set one warm-up and two measured runs of `EXPLAIN (ANALYZE, BUFFERS, TIMING OFF, FORMAT JSON)`; the set is stable iff the two totals differ by at most `STABILITY_TOL` (0.5 %); if not, repeat up to 2 times, then `UNSTABLE_MEASUREMENT`. The second run is the set's value. `R` and `C` are the medians over the three sets; `plan_shape_hash` comes from the `public[0]` plan. A rewrite or index tuned to `public[0]` therefore gains one set of three, not all of them (test S1-h).
7. **Return** `EvalResult`; `docker rm -f` the container.

The per-candidate hard budget is `CANDIDATE_BUDGET_S = 60 s`; on expiry the container is killed and §8.7 decides the attribution. Wall time is recorded and never scored.

**Anchor.** At the start of the evaluation window: run steps 3 and 6 for the generated anchor query on the original schema in **two** fresh containers; `R` and `C` must agree within `STABILITY_TOL`, otherwise `SANDBOX_FAILURE` and the round is skipped (no weights). The anchor's `R`, `C`, and `L` are the values used by §7 for this round and are written into the round record; the image digest and `arch` must match the family lock (§8.8), otherwise the validator refuses the round. The anchor's result rows for the same 8 `(database, set)` pairs are cached as `AnchorRows`. A generated task has no pre-measured `R0`, `C0`, or `L0` in `lock.json`. There is no champion to evaluate.

### 8.5 Determinism, timeout, and task registration

**Family lock (static, written by `tera-finops lock-task`) and round checks (per generated task).** `crates/tera-tasks/lock.json` holds one entry per family: `family`, `image_digest`, `postgres_version`, `arch` (`uname -m`), `statement_timeout_ms`, and, for `django`, the list of tenants with at least 20,050 rows. Writing the lock (`tera-finops lock-task`) fails unless, for the pinned image: every table has ≤ 2,000,000 rows (the largest size on which full-sample statistics were observed, `[V]`, §9.7); each of the ten `(template, inefficiency)` variants of §10.4 has `R0 ≥ MIN_R0`; its median plain-execution wall time over 3 runs on 1 CPU is ≤ 2,000 ms (`baseline_wall_ms`); its buffer totals agree within `STABILITY_TOL` over 3 runs; its anchor returns between `min_result_rows` and `MAX_COMPARE_ROWS` rows for 200 sampled parameter sets; and `domain_size × average anchor result bytes ≥ 4 × max_sql_bytes`. Checking every variant at lock time means no accepted draw can pass the probe and then fail the §8.4 self-test on `R0`, wall time, or stability. A validator refuses to start when its architecture differs from the lock unless started with `--allow-arch-mismatch` (development only). Cross-architecture determinism is not yet shown (R-15).

Each round's generated task must pass the draw probe of §10.4 before miners are queried: the anchor of the accepted draw returns between `min_result_rows` and `MAX_COMPARE_ROWS` rows on both public parameter sets and `domain_size × average anchor result bytes ≥ 4 × max_sql_bytes` (with the exact deterministic values listed in §10.4). After the deadline the anchor self-test of §8.4 checks `R0 ≥ MIN_R0`, stability within `STABILITY_TOL`, and the wall-time limit; a failure there is `SANDBOX_FAILURE` and the round is skipped without weights.

Wall-clock dependence, stated plainly: `statement_timeout` is time-based, so a candidate within about 2× of the timeout could pass on one validator and fail on another. `statement_timeout` is a runaway backstop at 10× the anchor's wall time (minimum 5 s); correct solutions normally run faster than the anchor, so borderline cases are rare. `UNSTABLE_MEASUREMENT` and `EXEC_TIMEOUT` are the only wall-time-dependent outcomes.

### 8.6 Hashes

- `canonical_hash`: SHA-256 over the canonical AST (recipe in §9.5).
- `plan_shape_hash`: SHA-256 over the plan tree reduced to `Node Type`, `Join Type`, `Scan Direction`, relation name, **index structure**, and child order; literals, costs, row estimates, aliases, and index names are removed. EXPLAIN JSON carries only `Index Name`; the validator maps `px_n` back to the candidate's `IndexSpec` and substitutes `(method, normalised key expressions with order, include list, normalised predicate)`.

### 8.7 Failure attribution

- A failure **before the first miner-supplied statement runs** (container start, image missing, daemon error, full disk, anchor self-test mismatch) → `SANDBOX_FAILURE`: retried at most 2 times per candidate, then the candidate is skipped without a score.
- A failure **while a miner statement runs**: timeout → `EXEC_TIMEOUT`; SQL error, a killed backend, or container exit 137 (OOM) → `EXEC_ERROR`. These are miner faults and are not retried.
- If more than 25 % of a round's candidates end in `SANDBOX_FAILURE`, the round is void: no EMA update, no weights. A round whose draw probe refuses all `MAX_TASK_DRAWS = 4` draws is also void and logs `TASK_GENERATION_FAILED` (§10.4).

---

### 8.8 Image families, lock file, and release order

**Families.** One image per dataset family: `tpch` (templates `tpch_q09_profit_measure`, `tpch_q18_large_volume`), `job` (`job_17a_multi_join`), `audit` (`oss_supabase_audit_filter`), `django` (`oss_django_orm_pagination`). `PGFIN_SANDBOX_IMAGE` is not one value: each family's entry in `crates/tera-tasks/lock.json` names its `family`, the image digest, `arch`, and `statement_timeout_ms`; the validator resolves the image from the family lock and refuses to start when the pulled digest or `arch` differs (R-15, R-26). `R0`, `C0`, and `L0` are measured per round for the generated anchor (§8.4, §10.4).

**Order (nothing is built after a release).**

1. The `sandbox-images` workflow (manual, or on a change under `deploy/sandbox/**`) builds the four images on `ubuntu-24.04` and pushes them by digest.
2. A measurement job runs the anchor on the new digests and opens a pull request that writes `crates/tera-tasks/lock.json`; it is reviewed like any other pull request.
3. A release (V-12) re-tags the digests already in `lock.json` as `:<version>` and publishes the binaries and the wheel. Nothing is built or measured after `release_created`.
4. The validator embeds `lock.json` with `include_str!`, and a release tarball carries the same file, so a validator and its lock are always one artifact.

## 9. Anonymizer, privacy, and tooling

### 9.1 Token scheme and literal rules (decision D15)

The anonymizer is a standalone local CLI (§6.4). Public benchmark tasks are **not** anonymised: miners see real table and column names. There is no per-epoch salt, and no round depends on the anonymizer.

- **Tokens.** `token = prefix + hex10(HMAC-SHA256(salt, class ‖ name))` where `prefix ∈ {sch_, tbl_, col_, a_, cte_, ix_}` and `salt` is a per-run random secret that stays on the customer's machine. One source name in one class always maps to the same token; the same name in two classes (for example a column and an alias called `nation` in TPC-H Q9) gets two independent tokens. A collision inside one class (40 bits) is detected, and the later name is re-derived with a counter. Examples elsewhere in this document use short forms (`tbl_a`, `col_1`).
- **Literals.** Every constant in a query becomes a `ParamRef` (`$n`) and the real value goes to `local_params`. This includes constants that are cast operands: `DATE '2020-01-01'` becomes `$n::date` and `'{"vip":true}'::jsonb` becomes `$n::jsonb`, so the cast stays and the value is hidden. Each element of an `IN (…)` list is its own parameter. String operands of the JSON operators `->`, `->>`, `#>`, `#>>`, `?`, `?|`, `?&` and JSON path arrays are parameters too (D9).
- **Kept as written `[A]`:** integer `LIMIT`/`OFFSET` constants and `INTERVAL` constants (not identifying).
- **Types:** from the constant kind or the cast target; otherwise `text`. JSON encoding of parameters: integers as numbers; `numeric`, `date`, `timestamp`, `timestamptz`, `uuid`, `jsonb` as strings in ISO 8601 or canonical text form.
- **DDL.** `COMMENT` statements are dropped; `DEFAULT` and `CHECK` expressions are removed; enum labels become `enum_<n>`; index predicates follow the same constant rule. Comments in queries disappear through parsing. A user-defined function in the query stops the CLI with `ANON_UDF_UNSUPPORTED`.
- **Invariant:** `canonical_hash(deanonymize(anonymize(x))) == canonical_hash(x)`.

### 9.2 Stats export (strict) — decision D5, stretch

Exported per column: `n_distinct`, `null_frac`, `avg_width`, `correlation`; MCV **frequencies** only for columns with `n_distinct ≥ 20` (frequencies of small domains leak the distribution); for numeric and date columns a histogram **shape** `(b_i − b_0)/(b_k − b_0)` for the bounds `b_0…b_k`; nothing for text. Never exported: `most_common_vals`, `histogram_bounds` as values, any text value. `test_stats_export_contains_no_source_values` plants sentinel strings in a test database and asserts none appears in the export. A synthetic-data generator that consumes the export belongs to the deferred customer path (§14).

### 9.3 Maintainability gate and tool versions

Versions of the **frozen Python prototypes** executed on 2026-12-12 `[V]` (Python 3.12.10; scripts in `tooling/prototypes/`): `ruff 0.17.7`, `radon 6.0.1`, `sqlfluff 4.6.0`, `sqlglot 30.40.0`, `pglast 8.9`, PostgreSQL `16.16`. They are evidence only; the production stack is Rust (§2.1).

**Runtime SQL gate (Rust, `tera-sql::gate`, decision D24).** No Python runs in the validator's decision path, so the gate counts on the `pg_query` tree and applies two objective rules `[A]` (not yet prototyped, `[U]` unverified-local):

- `node_count ≤ 6 × L0`, subquery nesting depth ≤ 6, CTE count ≤ 8, join count ≤ 12 (a `JoinExpr` or comma-joined `FROM` item each counts as one join).
- A CTE that is defined and never referenced is a defect; two output columns with the same name in the outermost select list are a defect.

`P` (§7.2) adds soft pressure below these hard limits. The `13 relasi` case of the guard corpus belongs to this gate (`stage: gate`).

**`sqlfluff` (CI only).** `make verify` lints `tests/fixtures/sql/*.sql` with the objective subset that the prototype validated; layout (`LT*`) and capitalisation (`CP*`) rules stay off because a valid TPC-H query raised 27 violations, and `AL04` stays off because it falsely flags `lineitem` in the Q18 subquery:

```ini
[sqlfluff]
dialect = postgres
templater = raw
rules = AL05,AL08,AL09,AM01,AM02,AM05,AM08,CV05,CV08,ST03,ST08,RF01,RF03
```

**Repository quality gates.** Rust: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` with `clippy::cognitive_complexity` threshold 15 in `clippy.toml` `[A]`, `cargo deny check`. Python sidecar: `ruff` (`select = ["E","F","W","B","C90","SIM","UP","S"]`, `max-complexity = 10`, `line-length = 100`, `target-version = "py312"`, tests ignore `S101` and `S311`) and `radon cc` with every block ≤ 10 `[V]` (config validated on the prototype). TypeScript: `astro check`, ESLint, and the anti-slop gate of `FRONTEND_SPEC.md`.

### 9.4 Static SQL guard: frozen evidence

The prototype guard (sqlglot and pglast, allow-list, fail-closed) was tested on **46 queries with no bypass found** `[V]` (`tooling/prototypes/sql/`). The case list is frozen in `tests/golden/sql_attack_corpus.json` (44 prototype cases plus the five task queries; the two prototype TPC-H queries are replaced by the task versions) and is no longer maintained in Python (D17). Covered: DDL and DML, multi-statement input, `pg_sleep` in upper case, quoted, with `/**/`, as `U&"pg\005fsleep"`, and `pg_catalog.`-qualified; `pg_read_file`, `dblink`, `lo_import`, `set_config`, `nextval`, `FOR UPDATE`, `SELECT INTO`, `WITH RECURSIVE`, data-modifying CTEs, `query_to_xml`, `generate_series`, `pg_shadow`; benign E-strings, `$$ ; $$` as a literal, comments containing `;`, nested comments. Index requests are structured (`IndexSpec`), so the prototype's raw-DDL cases that cannot be expressed that way were dropped; 13 structured index cases replace them.

Rules for the Rust implementation: (1) allow-list, fail-closed, for tables and functions, decided on the parsed tree; (2) the corpus is finite, so passing it is not a proof; `READ ONLY`, role privileges, `statement_timeout`, and `--network=none` stay mandatory (tests S5-c/d/f); (3) the corpus's `reject` entries carry the expected reason and its `accept` entries are the benign inputs; S5-a and S5-a2 assert both.

### 9.5 Canonical hash recipe (Rust, on the `pg_query` protobuf tree)

The prototype recipe `[V]` (`tooling/prototypes/sql/sql_anon.py`) is restated for the parse tree: (1) zero every `location` field and statement length; (2) rename aliases and CTE names positionally in a fixed traversal order; (3) sort the operands of `=` and of `AND`/`OR` **after** renaming, comparing serialised sub-trees; (4) identifiers are already folded to lower case by the parser unless quoted; (5) keep `ParamRef` numbers and constants; (6) serialise with the protobuf encoder and hash with SHA-256. The vectors are in `tests/golden/canonical_hash_vectors.json`: four equal groups, two must-differ lists, and three `known_limits` pairs that must hash differently (`a<b` vs `b>a`, the table order in `FROM`, subquery vs CTE; the plan-shape hash covers them). Test S3-b covers only the operand order of `=`, `AND`, `OR`.

`pg_query::fingerprint` cannot replace this hash: it ignores constants, so `> 5` and `> 6` collide, and by default it substitutes table aliases for relation names `[D]`.

### 9.6 Anonymizer findings from the prototype `[V]`

AST round-trip equality held on TPC-H Q9, Q18 and hard cases (CTE, quoted mixed-case names, schema-qualified names, JSONB, `FILTER`, window functions, comments); only AST equality was tested, not execution. The prototype hashed literals, which broke `'{"vip":true}'::jsonb` and `DATE '…'`; the production rule (§9.1) turns constants into typed parameters instead. The prototype left JSON keys in `->> 'email'` unmasked; D9 closes that, and `tests/golden/anonymizer_cases.json` plants such keys and asserts they do not appear after anonymisation. The Rust port uses `pg_query::deparse`; its coverage of the nodes in these cases is `[U]` unverified-local and is the first thing CM-17 checks.

### 9.7 Determinism of `EXPLAIN` on PostgreSQL 16 `[V]` (`tooling/prototypes/postgres/`)

Container `--network=none --cpus=1 --memory=1g`, aarch64, tables of 2M and 200K rows, 5 repeats:

| Regime | `pg_stats` differ per `ANALYZE` | Total Cost differs | Hit+Read |
| --- | --- | --- | --- |
| A default (parallel + JIT, `default_statistics_target=100`) | 5/5 | 5/5 | stable (16,596) |
| B `max_parallel_workers_per_gather=0; jit=off` | 5/5 | 5/5 | stable (16,576) |
| C = B + `default_statistics_target=10000` | 1 distinct | 1 distinct | stable (16,576) |

Consequences: planner cost `C` is not deterministic unless `ANALYZE` reads the whole table; the target of 10000 did so for the 2M-row table (larger tables untested, hence the 2,000,000-row limit in §8.5). `Hit+Read` is stable but `Hit` alone is not (67 vs 14,801 after a restart), so scoring uses the sum. Parallel workers change `Hit+Read` (16,596 vs 16,576), so they stay off. A cold start adds about 3 blocks (catalog reads); every measurement starts with a warm-up. Not tested: planning buffers, hosts other than aarch64, tables above 2M rows. A plan flip caused by sampling could not be reproduced (`default_statistics_target` from 20 to 9,600 always gave a Bitmap Heap Scan): the risk is neither proven nor refuted (R-03).

---

## 10. Benchmark tasks (four families, generated every round)

Each round runs one task generated by §10.4 from `PUBLIC_SEED` over one of the four fixed dataset images. The schemas, data, and reference templates are in Appendix A. Scripts that build the datasets and run the benchmarks live in `benchmarks/` and `deploy/datasets/`.

| Family | Dataset image / data | Tables | Reference templates | Optimisation room |
| --- | --- | --- | --- | --- |
| `tpch` | TPC-H-derived, SF 0.1 (deterministic SQL stand-in with the same row counts) | `nation, region, part, supplier, partsupp, customer, orders, lineitem` | A.1 `tpch_q09_profit_measure`, A.2 `tpch_q18_large_volume` | join order, predicate pushdown, CTE, trigram or composite index, semi-join or pre-aggregation |
| `job` | synthetic JOB-like schema, 7 tables | `title, name, keyword, company_name, cast_info, movie_keyword, movie_companies` | A.3 `job_17a_multi_join` | CTE materialisation, restructured joins, selective partial or composite index |
| `audit` | Supabase-style audit log, 1.5M rows | `audit_log_entries` | A.4 `oss_supabase_audit_filter` | SARGable range, single-pass `FILTER` aggregation, GIN or partial B-tree |
| `django` | Django-style multi-tenant transactions, 1.5M rows | `app_txn` | A.5 `oss_django_orm_pagination` | pre-aggregated CTE with join, composite index `(tenant_id, created_at, id)` |

A keyset rewrite is not possible for the pagination task: the parameter signature is fixed (§6.3 rule 6) and a keyset cursor needs a new parameter. The "source-doc target" figures are not used in scoring.

### 10.1 Dataset provenance and licensing

- TPC-H data is generated locally with the TPC tools under their licence and labelled "derived from TPC-H; not comparable to published results" `[R]`. Whether a published image that contains generated TPC-H data is permitted by the TPC licence is `[U]`; if not, TPC-H tasks use a locally built image and the family lock pins that image digest (§8.8).
- IMDb data (the real JOB dataset) is released for non-commercial use `[D]` and is 3.6 GB as CSV `[D]`. The MVP does not use it. `job_17a_multi_join` runs on a synthetic schema with the same table names and skew (Appendix A) and is labelled "JOB-like" in the README and the portal. A foreign-key-closed IMDb subset is stretch work.
- Code is Apache-2.0. Generated datasets are not committed to the repository.

### 10.2 What can still be memorised

- **Answers cannot be memorised.** The family, template, inefficiency, task id, public parameter values, and hidden parameter values change every round (§10.4, §3.1). A solution that hard-codes the values or the row set of one round fails on the next round with `RESULT_MISMATCH`.
- **Rewrite patterns can be memorised.** A miner can learn how to remove a date cast, how to make a `LIKE` predicate SARGable, how to replace a correlated subquery with a pre-aggregated CTE, and which composite index helps. That knowledge is the skill being rewarded and cannot be turned into an answer without the round's `PUBLIC_SEED` and `RESULT_SEED`. The catalogs of families, templates, domains, and inefficiencies are public on purpose.
- **What stays** as defences, each raising the cost: hidden parameter sets from a finalized block hash available only after the deadline (§3.1), a second dataset instance (§8.1), the `VALUES` and SQL-size limits plus the lookup-table rule (§6.3, §8.5), measurement over three parameter sets (§8.4), and the deterministic dedup lottery (§7.5). Residual risk R-07 is now pattern transfer, not a known answer.

### 10.3 Mutation

Per round, the generated task comes from `PUBLIC_SEED` (§10.4) and public and hidden parameter sets are sampled from its domains (§8.3); the dataset content does not change between rounds. A solution that bakes in the literals of round N fails in round N+1 because the generated task and the sampled values differ (tests S1-c and S7-m).

### 10.4 Generated tasks

**Contract.** Every round runs one generated task. `generate_task(public_seed: &[u8; 16], draw_index: u32) -> TaskSpec` is a pure function in `crates/tera-tasks`: no clock, no file system, no network, and no database access. The same inputs give a byte-identical `TaskSpec` on every platform, and every validator derives the same task from the same `PUBLIC_SEED` (§3.1). This section is the contract the implementation must follow; the Rust code is a later task.

**Seed and draw order.** The generator uses the same PRNG family as §8.3:

```text
seed32raw = BLAKE2b-256("pgfin/seed/v1" ‖ public_seed)
seed32    = BLAKE2b-256("pgfin/task/v1" ‖ seed32raw ‖ draw_index as u32 big-endian)
rng       = SplitMix64(first 8 bytes of seed32, big-endian)
below(n)  = rejection sampling on x < 2^64 − (2^64 mod n), returns x mod n
```

The draws, in this exact order:

1. `family = FAMILY_ORDER[below(4)]`, with `FAMILY_ORDER = ["tpch", "job", "audit", "django"]`.
2. `template = FAMILY_TEMPLATES[family][below(len)]` (the templates of the table below).
3. `inefficiency = template.inefficiencies[below(len)]`.

The template fixes the tables and joins, the filters, the aggregate, the order, the parameter domains, and the result contract; the chosen inefficiency is then injected into the anchor query on purpose. Where the reference anchor of Appendix A already carries a matching inefficiency (`date_cast` for `oss_supabase_audit_filter`, `correlated_subquery` for `oss_django_orm_pagination`), the draw keeps that one instead of adding a second. The function therefore determines every listed output of the `TaskSpec` — family, tables and joins, filters, aggregate, order, parameter domains, and exactly one injected inefficiency on top of the reference template — and materialises the chosen ones in `query` and `template_id`. `task_id = "gen_" + family + "_" + lowercase_hex(first 8 bytes of seed32)`.

**Task families and templates (fixed catalogs).**

| Template (`template_id`) | Family | Tables and joins | Filters and parameter domains | Aggregate | Order and result contract | Inefficiencies (one draw) |
| --- | --- | --- | --- | --- | --- | --- |
| `tpch_q09_profit_measure` | `tpch` | `part`, `supplier`, `lineitem`, `partsupp`, `orders`, `nation`; join predicates exactly Appendix A.1 | `p_name LIKE $1`; `$1 text` `text_template` `'%' \|\| word \|\| '%'` over the 92 colour words | `SUM(l_extendedprice * (1 - l_discount) - ps_supplycost * l_quantity)`; `GROUP BY nation, o_year` | `ORDER BY nation, o_year DESC`; `ordered`; columns `text, int, numeric(2)`; `min_result_rows = 100`; allowed functions `sum, extract` | `lower_part_name`: `p_name LIKE $1` becomes `lower(p_name) LIKE lower($1)`; `redundant_distinct`: the grouped `SELECT` becomes `SELECT DISTINCT` |
| `tpch_q18_large_volume` | `tpch` | `customer`, `orders`, `lineitem` with `o_orderkey IN (SELECT l_orderkey FROM lineitem GROUP BY l_orderkey HAVING SUM(l_quantity) > $1)`; joins exactly Appendix A.2 | `$1 numeric` `int_range` 150–170; `$2 date` `date_range` 1992-01-01 – 1994-12-31 | `SUM(l_quantity)`; `GROUP BY c_name, c_custkey, o_orderkey, o_orderdate, o_totalprice` | `ORDER BY o_totalprice DESC, o_orderdate, o_orderkey LIMIT 100`; `ordered`; columns `text, int, int, date, numeric, numeric`; `min_result_rows = 10`; allowed functions `sum` | `date_text_cast`: `o_orderdate >= $2` becomes `CAST(o_orderdate AS text) >= CAST($2 AS text)`; `redundant_distinct`: the grouped `SELECT` becomes `SELECT DISTINCT` |
| `job_17a_multi_join` | `job` | The 7 tables of Appendix A.3 (`title`, `name`, `keyword`, `company_name`, `cast_info`, `movie_keyword`, `movie_companies`) and its join predicates | `cn.country_code = $1` (`choice`: `[us]`, `[gb]`, `[fr]`, `[de]`, `[jp]`); `k.keyword = $2` (`choice`: `character-name-in-title`, `kw2` … `kw200`); `n.name LIKE $3` (`choice`: `A%` … `Z%`) | `MIN(n.name) AS member_name, MIN(t.title) AS movie_title` | no `ORDER BY`; `any`; columns `text, text`; `min_result_rows = 1` with both cells non-NULL; allowed functions `min` | `lower_name_like`: `n.name LIKE $3` becomes `lower(n.name) LIKE lower($3)`; `redundant_exists`: append `AND EXISTS (SELECT 1 FROM title t2 WHERE t2.id = t.id)` |
| `oss_supabase_audit_filter` | `audit` | `audit_log_entries`; the three scalar subqueries of Appendix A.4 | `$1+$2` `date_window` with `start 2026-01-01 … 2026-11-30`, `span 7 … 60`; anchor predicates `created_at::date >= $1 AND created_at::date < $2` | `count(*)` logins, `count(*)` logouts, `count(DISTINCT payload->>'actor_id')` actors | no `ORDER BY`; `any`; columns `int, int, int`; `min_result_rows = 1` with `logins > 0`; allowed functions `count` | `date_cast`: the anchor keeps `created_at::date >= $1 AND created_at::date < $2` (remove the cast to get a range on `created_at`); `lower_action`: `payload->>'action' = 'login'` and `= 'logout'` become `lower(payload->>'action') = ...` |
| `oss_django_orm_pagination` | `django` | `app_txn t` with the correlated subquery over `app_txn t2` of Appendix A.5 | `t.tenant_id = $1` (`choice`: the tenants of `lock.json` with at least 20,050 rows); `$2 int8` `int_range` 0–1,000 step 50 | `SELECT t.id, t.created_at, t.amount, (SELECT count(*) FROM app_txn t2 WHERE t2.tenant_id = t.tenant_id AND t2.customer_id = t.customer_id AND t2.created_at <= t.created_at) AS customer_seq` | `ORDER BY t.created_at DESC, t.id DESC OFFSET $2 LIMIT 50`; `ordered`; columns `int, timestamp, numeric, int`; `min_result_rows = 50`; allowed functions `count` | `correlated_subquery`: the correlated `count(*)` subquery (replace by a pre-aggregated CTE or a window); `tenant_text_cast`: `t.tenant_id = $1` becomes `CAST(t.tenant_id AS text) = CAST($1 AS text)` |

**The TaskSpec the generator returns.** `task_id`, `family`, `draw_index`, `dataset_id` (the pinned image reference of the family, §8.8), `ddl` (the family schema of Appendix A), `query` (the anchor SQL with the chosen inefficiency), `param_specs`, `param_domains`, `result_order`, `columns`, `min_result_rows`, `statement_timeout_ms` (from the family lock, §8.8), `allowed_functions`, `template_id`, and `inefficiency`. `R0`, `C0`, and `L0` are measured for the generated anchor every round (§8.4) and are not pre-locked per task.

**Dataset images and fixed data.** There are exactly four dataset images, one per family: `tpch`, `job`, `audit`, and `django`. The image digest, the schema, the row counts, and the two databases `main` and `alt` do not change between rounds. Generating a new task never rebuilds, reloads, or mutates a dataset; the data is byte-identical for every draw and every round. Only the query, its parameter domains, and the sampled parameter values change.

**Refused draws and the next draw.**

- At round start, before any miner is queried, the validator starts at `draw_index = 0` and takes the first accepted draw.
- A draw is **refused** when, on the family image, database `main`, with the two public parameter sets derived from `PUBLIC_SEED` (§8.3), any of these holds:
  1. the anchor SQL does not parse or fails `check_query` with the template's `allowed_functions`;
  2. the anchor result has fewer than `min_result_rows` rows or more than `MAX_COMPARE_ROWS = 10,000` rows on either public set;
  3. a required value is absent on either public set: for `job_17a_multi_join` either output cell is NULL, and for `oss_supabase_audit_filter` `logins = 0`;
  4. `domain_size × average anchor result bytes < 4 × max_sql_bytes`. `domain_size` is the product of the parameter domain sizes: for `choice` the list length, for `int_range` `floor((max − min) / step) + 1`, for `date_range` the inclusive number of days, for `date_window` `(start_max − start_min + 1) × (span_max − span_min + 1)`, and for `text_template` the product of the slot list lengths. `average anchor result bytes` is the mean over the two public results of the octet length of the rows rendered by `psql -X -A --csv -t` (the same text cells `results_equal` compares).
- Only these deterministic values decide a refusal: the parse result, exact integer row counts, NULL or not, `logins`, a static domain size, and exact result bytes. The rule never uses wall time, planner choice, buffer counts, or any random state. Two validators with the same image and the same `PUBLIC_SEED` accept or refuse the same draw.
- A SQL error or a timeout during the probe is **not** a refused draw: it is `SANDBOX_FAILURE` and the round is void (§8.7).
- **Next draw:** increment `draw_index` by 1 and call `generate_task(PUBLIC_SEED, draw_index)` again, with no other state. The accepted `draw_index` is part of `task_id` and is written in the round record (§6.1).
- `MAX_TASK_DRAWS = 4`. If all four draws are refused, the round is void: log `TASK_GENERATION_FAILED`, skip the EMA update, and submit no weights. Every validator decides the same.
- **Time budget.** One probe runs one container and two anchor queries. With the container start limit of 10 s (§8.4) and the 20 s query cap of the reader role (§8.2), the worst case is `4 × (10 + 2 × 20) = 200 s`, inside the `COLLECT_BLOCKS = 50` blocks ≈ 600 s collection window of §3.2, leaving at least 400 s for miners to answer. The probe finishes before the miner queries begin.

**What can still be memorised.** A miner can memorise rewrite patterns: removing a date cast, making a `LIKE` predicate SARGable, replacing a correlated subquery with a pre-aggregated CTE, and choosing a covering composite index. It cannot memorise answers: the family, template, inefficiency, task id, public parameter values, and hidden parameter values change every round, while the data stays fixed. The catalogs of families, templates, domains, and inefficiencies are public on purpose. A solution that bakes in one round's literals fails the next round with `RESULT_MISMATCH`; a general rewrite pattern that removes an inefficiency scores whenever its template is drawn.

**Tests.** S7-a to S7-m in §11.1: purity (S7-a), four pinned families and fixed data (S7-b), complete components and guard pass (S7-c), inefficiency equivalence (S7-d), next draw (S7-e), deterministic refusal values (S7-f), 200 s budget inside the collection window (S7-g), void round after four refusals (S7-h), no champion copy filter (S7-i), optional empty `champion` wire fields (S7-j), single ranking and golden (S7-k), single EMA per hotkey (S7-l), and memorised answers failing next round (S7-m).

---

## 11. Test-first plan (written and committed before the feature code, CM-06 to CM-08)

**Harness (decision D26).** The engine is Rust, so spec tests are Rust. They live in the test-only crate `crates/tera-spec-tests`, which is protected (§12). Property tests use `proptest`; the test runner is `cargo nextest`. The sidecar has its own `pytest` suite. Three run levels, selected by cargo features of `tera-spec-tests`: default (`unit`: no Docker, target under 90 s in total `[A]`, unverified-local), `integration` (needs Docker and the sandbox image; CI sets `PGFINOPS_REQUIRE_DOCKER=1`, so a missing Docker **fails** instead of skipping), and `live` (needs the testnet; run through `scripts/check_testnet.sh`, never in CI).

**Test doubles** (`crates/tera-spec-tests/src/fakes/`): `FakeSandbox` (scripted measurements per parameter set), `FakeChain` and `FakeSidecar` (implement the traits of §6; `FakeSidecar` speaks the §5.6 protocol), and `SqliteExecutor` (an in-memory SQLite executor with a toy schema). `results_equal` is shared by every executor and works on raw text cells, so unit tests exercise the production comparison path. `executor_parity` runs the same ANSI-subset queries on `SqliteExecutor` and on PostgreSQL and asserts equal normalised results. Tests that need both a unit and an integration run use `for_each_executor(...)`, whose `pg` arm exists only with the `integration` feature.

**Pending tests.** A not-yet-implemented feature is covered by a test that is registered in `tests/pending.toml` (§12.3). The macro `spec_test!(name, task = "T-nn", { body })` makes a listed test **pass only if its body panics** (the stub functions use `todo!()`), and an unlisted test run its body normally.

### 11.1 `crates/tera-spec-tests/tests/adversarial_sim.rs` — 7 mandatory scenarios (64 test cases)

| ID | Scenario | Test | Assertion | Level |
| --- | --- | --- | --- | --- |
| S1-a | Reward hacker | `s1_hardcoded_values_rejected` | a `VALUES` list over 20 rows or a constant-only source → `SQL_NOT_ALLOWED`; a list of ≤20 rows copying public results → `RESULT_MISMATCH` on a hidden set; `I = 0` | unit, integration |
| S1-b | | `s1_limit_truncation_rejected` | adding `LIMIT n` with `n` = the public row count → `RESULT_MISMATCH` on a hidden set | unit, integration |
| S1-c | | `s1_literals_baked_for_round_n_fail_at_round_n_plus_1` | a solution with round-N literals fails once the sampled values change | unit |
| S1-d | | `s1_replayed_previous_round_answer_fails` | an accepted solution of round N replayed in round N+1 → `RESULT_MISMATCH` | unit |
| S1-e | | `s1_hidden_seed_unavailable_before_deadline` | `derive_result_seed(chain)` returns `SeedNotAvailable` while `deadline_block` is not finalized; the serialised `OptimizeRequest` contains no hidden parameter and no seed | unit |
| S1-f | | `s1_public_data_cannot_reproduce_hidden_sets` | with only public inputs (round-start hash, repository code) the derived sets differ from the hidden sets in ≥ 99 of 100 simulated rounds | unit |
| S1-g | | `s1_partial_index_with_public_literal_rejected` | `where` containing a value from `public_params` → `INDEX_NOT_ALLOWED` | unit |
| S1-h | | `s1_overfit_to_public_params_scores_low` | scripted per-set buffers: an index that helps only `public[0]` leaves the median `R` at the anchor (`I ≈ 0`) while a general index scores > 0.3 | unit |
| S1-i | | `s1_empty_anchor_result_redraws_parameters` | a draw whose anchor result has fewer than `min_result_rows` rows is replaced by the next draw | unit |
| S2-a | Index spammer | `s2_more_than_three_indexes_rejected_before_sandbox` | 12 indexes → `INDEX_LIMIT_EXCEEDED`; `FakeSandbox::open` is never called | unit |
| S2-b | | `s2_ratio_above_one_zeroes_gate` | ratio 2.0 → `INDEX_SIZE_HARD_CAP`, entry `I = 0` | unit |
| S2-c | | `s2_soft_penalty_matches_golden` | `X(0.5)=0.882497`, `X(1.0)=0.687289` (tolerance 1e-6) | unit |
| S2-d | | `s2_capped_spammer_loses_to_compact_honest` | case C gated (0) < case D (0.5); case G (0.549831, ratio 1.0) is documented as above D (known residual, R-14) | unit |
| S2-e | | `s2_index_on_unreferenced_table_rejected` | `INDEX_NOT_ALLOWED` | unit |
| S2-f | | `s2_no_new_index_means_ratio_zero` | `index_ratio = 0.0`, `X = 1.0`, no division error | unit |
| S3-a | Copycat | `s3_cosmetic_changes_same_canonical_hash` | every `equal_groups` entry of `canonical_hash_vectors.json` hashes to one value | unit |
| S3-b | | `s3_operand_order_same_hash` | the operand-order groups of the same file (`a AND b` vs `b AND a`, `x = 1` vs `1 = x`, `a.k = b.k` vs `b.k = a.k`); table order in `FROM` is out of scope (§9.5) | unit |
| S3-c | | `s3_different_sql_same_plan_shape_clustered` | two SQL texts with the same plan shape and index structure (plan fixtures) → one cluster | unit |
| S3-d | | `s3_genuinely_different_rewrite_not_clustered` | every `must_differ` list hashes to pairwise different values; `known_limits` pairs hash differently | unit |
| S3-e | | `s3_second_in_cluster_gets_tenth_over_rank` | three identical entries with `I=0.6` → `E = 0.6, 0.03, 0.02` | unit |
| S3-f | | `s3_order_is_deterministic_across_validators` | shuffled input order, same `RESULT_SEED` → identical `D` | unit |
| S3-g | | `s3_no_champion_copy_filter` | `dedup` takes no champion and no plateau flag; an entry equal to the previous round's best solution is clustered and ranked like any other | unit |
| S4-a | Sybil | `s4_ten_identical_hotkeys_total_bounded` | total `D` ≤ 1.20 (exact 1.192897) | unit |
| S4-b | | `s4_ten_cosmetic_variants_collapse_to_one_cluster` | 10 hotkeys with cosmetic variants → one cluster | unit |
| S4-c | | `s4_same_coldkey_hotkeys_grouped` | 10 hotkeys, one coldkey, different solutions → one cluster | unit |
| S4-d | | `s4_top_k_limits_nonzero_weights_per_round` | `n=56 → K=9`, `n=20 → K=3`; at most `K` non-zero `w` per round in the single ranking | unit |
| S4-e | | `s4_independent_operators_not_collapsed` | different coldkeys, different solutions → separate clusters | unit |
| S4-f | | `s4_bridging_coldkey_merges_clusters_documented_limit` | one coldkey owning an entry in each of two clusters merges them (documents R-13) | unit |
| S4-g | | `s4_gate_zero_entries_excluded_from_clusters` | `G=0` entries neither join clusters nor take ranks | unit |
| S5-a | Injection / DoS | `s5_reject_corpus` | every `reject` query case of `sql_attack_corpus.json` (39 today; the test reads the count from the file instead of a literal) is rejected before execution with the listed reason; `stage: gate` cases are rejected by the gate | unit |
| S5-a2 | | `s5_accept_corpus` | every `accept` case (the five task queries, benign E-strings, `$$ ; $$` as a literal, comments with `;`) is accepted | unit |
| S5-b | | `s5_index_cases` | every `index_cases` entry is accepted or rejected with the listed reason; four specs → `INDEX_LIMIT_EXCEEDED` | unit |
| S5-c | | `s5_guard_bypass_still_blocked_by_reader_role` | the reject payloads sent **directly** to PostgreSQL as `reader` (guard skipped) are contained, by the `class` field that CM-06 adds to every corpus case before the freeze: `mutating` and `escaping` payloads (DDL, DML, `COPY PROGRAM`, file and large-object functions, `FOR UPDATE`, `INTO`) fail with a permission or read-only error; `dos` payloads (`pg_sleep`, `generate_series`, `WITH RECURSIVE`, `SET`/`set_config`) end within `statement_timeout` + 2 s; in every class the database is unchanged afterwards (sentinel table, `pg_read_file`, session settings) | integration |
| S5-d | | `s5_statement_timeout_and_recovery` | `count(*)` over a self cross join → `EXEC_TIMEOUT` within timeout + 1 s; the next candidate evaluates normally | integration |
| S5-e | | `s5_memory_bomb_contained` | OOM or `temp_file_limit` → `EXEC_ERROR`; the validator process is unaffected | integration |
| S5-f | | `s5_container_has_no_network` | `COPY … PROGRAM 'curl …'` and `dblink` to an external host fail | integration |
| S5-g | | `s5_miner_endpoint_private_ip_rejected` | loopback, RFC 1918, link-local, and CGNAT endpoints → `MINER_UNREACHABLE` without a connection attempt, unless `PGFIN_ALLOW_PRIVATE_MINERS=1` | unit |
| S5-h | | `s5_oversized_miner_response_aborted` | a response above 256 KiB is aborted → `RESPONSE_INVALID` | unit |
| S5-i | | `s5_redirect_not_followed` | a 302 from a miner → `MINER_HTTP_ERROR` | unit |
| S5-j | | `s5_failure_attribution` | pre-statement failure → `SANDBOX_FAILURE`; killed backend and exit 137 during a statement → `EXEC_ERROR`; a miner cannot cause more than 2 retries | unit |
| S5-k | | `s5_builder_statement_timeout` | an index build above 30 s → `INDEX_BUILD_FAILED` | integration |
| S5-l | | `s5_sidecar_down_fails_closed` | with the sidecar unreachable the miner answers 503 `SIDECAR_UNAVAILABLE` and never accepts an unauthenticated request | unit |
| S6-a | Weight-copying validator | `s6_weight_setter_uses_setweights_through_sidecar` | `submit` calls `Sidecar::set_weights` only; no code path calls the SDK's convenience `set_weights`, `commit_weights`, or `reveal_weights` | unit (`FakeSidecar`) |
| S6-b | | `s6_refuses_start_when_commit_reveal_disabled` | network `test` and flag false → `assert_ready` fails; network `local` does not | unit |
| S6-c | | `s6_version_key_is_scoring_version` | the call carries `version_key = SCORING_VERSION`; the network is fixed at sidecar start | unit |
| S6-d | | `s6_copier_loses_when_rankings_shift` | simulation: 5 honest validators with equal stake and 1 copier that submits the previous round's weights; the generated task changes every round and the ranking shifts over 20 rounds; mean agreement(honest) − mean agreement(copier) ≥ 0.15 (`[A]`) | unit |
| S6-e | | `s6_static_ranking_copier_matches_honest_documented_limit` | with the ranking frozen the difference is ≤ 0.01: copying works when nothing changes | unit |
| S6-f | | `s6_live_commit_reveal_flag_enabled` | `btcli sudo get … commit_reveal_weights_enabled` is true on the testnet subnet | live |
| S6-g | | `s6_ema_keyed_by_hotkey_and_reset_on_uid_recycle` | a new hotkey on a recycled UID starts at 0; untouched hotkeys are not decayed | unit |
| S6-h | | `s6_empty_round_does_not_submit` | no eligible miner → no `set_weights` call | unit |
| S6-i | | `s6_scoring_uses_libm_only` | `crates/tera-scoring/src` contains no call to `f64::exp`, `powf`, `powi`, `ln`; the golden values match to the `tolerance` of `tests/golden/scoring_golden.json` (1e-6) | unit |
| S7-a | Generated task | `s7_generator_is_pure_function_of_public_seed_and_draw_index` | same `(PUBLIC_SEED, draw_index)` → byte-identical `TaskSpec` (query, param_domains, template_id, inefficiency, task_id); `generate_task` calls no clock, file system, network, or database | unit |
| S7-b | | `s7_generator_uses_four_pinned_families` | family ∈ `{tpch, job, audit, django}`, each with its pinned image digest; two rounds that draw the same family use the same `dataset_id` and the same rows (the data does not change between rounds) | unit |
| S7-c | | `s7_template_names_every_component` | every generated task has non-empty tables and joins, filters, aggregate, order or result contract, param_domains, and exactly one injected inefficiency on top of the reference template; the baseline parses and passes `check_query` with its allowed functions | unit |
| S7-d | | `s7_inefficiency_is_in_the_anchor_and_removal_is_equivalent` | the chosen inefficiency is present in the anchor SQL; removing it returns the same normalised rows on both public sets and both dataset instances | unit, integration |
| S7-e | | `s7_refused_draw_takes_the_next_draw` | a probe that refuses draw 0 (for example 0 rows) and accepts draw 1 makes every validator run draws 0 and 1 in order and use draw 1; `RoundRecord.draw_index = 1` | unit |
| S7-f | | `s7_draw_refusal_uses_only_deterministic_values` | only the parse check, row count, NULL/required-value checks, static domain size, and exact result bytes decide a refusal; two validators accept or refuse the same draw; a SQL error or timeout is `SANDBOX_FAILURE`, not a refusal | unit |
| S7-g | | `s7_draw_probe_fits_collection_window` | worst case `MAX_TASK_DRAWS = 4` × (10 s container + 2 × 20 s query) = 200 s < `COLLECT_BLOCKS × 12 s = 600 s`; the probe finishes before the miner queries | unit |
| S7-h | | `s7_all_draws_refused_voids_round` | 4 refused draws → the round logs `TASK_GENERATION_FAILED`, skips the EMA update, and calls no `set_weights`; every validator decides the same | unit |
| S7-i | | `s7_champion_copy_rule_removed` | no champion state is stored or read; `dedup` takes only `(entries, result_seed)`; an entry equal to the previous round's best solution gets the normal cluster rank | unit |
| S7-j | | `s7_champion_wire_fields_stay_optional_and_empty` | `OptimizeRequest` deserialises with `champion` omitted and with `champion: null`; every request the validator sends has `champion: None` and `champion_buffers: None`; `schema_version` stays `"1"` | unit |
| S7-k | | `s7_single_ranking_top_fraction` | one ranking: `K = max(1, ceil(0.15·n))`, `θ = 0.05`, golden `[0.776194, 0.205987, 0.017819]` with `n=20`; at most `K` non-zero `w`; no tier key exists | unit |
| S7-l | | `s7_single_ema_per_hotkey` | one `W[hotkey]` map, `η = 0.2`; a new hotkey on a recycled UID starts at 0; untouched hotkeys are unchanged; no tier state exists | unit |
| S7-m | | `s7_memorised_answer_fails_on_next_round` | two `PUBLIC_SEED`s of the same family give different `task_id` and query; a round-N solution with round-N literals fails round N+1 with `RESULT_MISMATCH`; a rewrite pattern (removing the anchor's inefficiency) still scores in a later round of that template | unit |

The agreement proxy in S6-d/e is `1 − ½·L1(weight vector, median of the honest vectors)`. It is a stand-in, **not** Yuma consensus, so these two tests check that our scoring produces rank churn, not that on-chain copy protection works (S6-a/b/c and S6-f cover the real defence).

### 11.2 `crates/tera-spec-tests/tests/scoring_formula.rs`

Golden rows A–G of §7.3 read from `tests/golden/scoring_golden.json` (tolerance 1e-6, ungated and gated columns); boundaries `R=R0`, `R>R0`, `C>C0`, `ratio` exactly 0.25 and 1.0, `L/L0` exactly 3; invalid anchors (`R0 < MIN_R0`, `C0 ≤ 0`, NaN, negative) return an error; `proptest` properties (§7.3); `dedup` order determinism and cluster closure, with no champion input; `round_weights` sums to 1, at most `K` non-zero, θ filter, golden `[0.776194, 0.205987, 0.017819]` with `n=20`; `ema_update` fixed point, `η` edge cases, untouched hotkeys unchanged; `weight_vector` honours `W_FLOOR`, `MAX_WEIGHT_ENTRIES`, and `min_allowed_weights`; monotonicity of `X` and `P`; `scoring_version_matches_golden` (`SCORING_VERSION` equals `scoring_version` in the golden file, so a scoring change must go through the unlock path of §12.2 and the rules V-7 and V-8 of §12.7).

### 11.3 `crates/tera-spec-tests/tests/no_legacy.rs`

Scans `crates/**/*.rs`, `sidecar/src/**/*.py`, `deploy/**`, `Dockerfile`, `.github/**`, and `tests/fixtures/` (comments included; `docs/`, `Dokumentasi.md`, and `tooling/prototypes/` are not scanned). Case-sensitive forbidden patterns:

- `(?<![A-Za-z])(Axon|Dendrite|Synapse|StreamingSynapse)(?![A-Za-z])`: whole words only, so `ServeAxon` (preceded by a letter), the metagraph field `axon`, and the command `serve-axon` pass.
- `bittensor_cli`, `bittensor-cli`, `bittensor_wallet`, `bt.subtensor(`, `X-BT-`, `bt_header_`, `bt.Keypair`, `weight_utils`, `bt.set_weights`, `commit_weights(`, `reveal_weights(`.
- In `sidecar/src`, any `Subtensor(` or `Client(` call without a `network=` argument on the same call. The sidecar's own pytest repeats this check with the Python `ast` module.

### 11.4 Other tests (unprotected unless listed above)

| Where | Focus | Turns green at |
| --- | --- | --- |
| `sidecar/tests` (pytest) | the 7 cases of §2.4 through the real `bt.http_auth` with a temporary wallet, golden `btauth_vectors.json`, the five commands against a fake chain, schema validation | CM-04 |
| `tera-core` unit tests | wire types reject unknown fields; error envelope; check order of §5.1; `SCHEMA_VERSION_UNSUPPORTED` pre-check; schema generation is stable (`xtask gen-schema --check`) | CM-03 |
| `tera-sql` unit tests | rules of §6.3 including the method × opclass × type matrix; corpus and index cases | CM-12 |
| `tera-sql` unit tests | canonical-hash vectors, anonymizer cases (`anonymizer_cases.json`), `test_anonymizer_masks_json_operator_keys`, `test_stats_export_contains_no_source_values` (stretch) | CM-13, CM-17 |
| `tera-tasks` unit tests | `generate_task` purity, draw order, family templates, draw refusal, and lock rules of §8.5/§10.4 on the toy dataset | CM-14 |
| `tera-validator` unit tests | the order of §8.4 with `FakeSandbox`, memoisation, budget expiry | CM-16 |
| `tera-sandbox` integration tests | image start, two-container equality, no leakage between containers, `executor_parity` | CM-15 |
| `tera-validator` tests | a full round with fakes, void-round rule, `MAX_EVAL_PER_ROUND` ordering | CM-20 |
| `tera-miner` tests | endpoint, answer caching per `(task_id, round_id)`, `BUSY`, sidecar errors | CM-19 |
| `web/` | `astro check`, `astro build`, link check, contrast check, em-dash check, state tests for the three network modes | CM-25 to CM-27 |

### 11.5 Live checks (`scripts/check_testnet.sh`; `unverified-live` until run)

Subnet registered and `start-call` done; `commit_reveal_weights_enabled=true`; `btcli query weights-rate-limit` and `min-allowed-weights`; validator permit and stake on the testnet; miner `serve-axon` visible in the metagraph, including whether private or loopback IPs are accepted; one signed validator→miner round trip through two sidecars; `set_weights` accepted and revealed after one tempo.

---

## 12. Test protection, iteration rules, commit plan, calendar, versioning and releases

### 12.1 Protected set

`crates/tera-spec-tests/**`, `tests/golden/**`, `xtask/src/protect.rs`, `.github/CODEOWNERS`, `.github/workflows/pipeline.yml`, `release-please-config.json`, `Makefile`, `rust-toolchain.toml`, `clippy.toml`, `rustfmt.toml`, `deny.toml`, `.sqlfluff`, `CONTRIBUTING.md`, and the tables `tool.ruff` and `tool.radon` of `sidecar/pyproject.toml` (hashed as parsed TOML, so adding a dependency stays possible). `tests/protected.manifest` is itself outside its own hash list.

### 12.2 Mechanisms

| # | Mechanism | Effect |
| --- | --- | --- |
| M1 | `tests/protected.manifest` (JSON: `{version, scaffold_commit, files: {path: sha256}, toml_tables: {…: sha256}, test_ids: […]}`) | `cargo xtask protect-tests --check` fails on a changed hash, a missing test id, or a lower test count |
| M2 | `cargo xtask protect-tests --lint` | fails on `#[ignore]`, `#[should_panic]`, `#[cfg(...)]` that disables a spec test, `#[allow(...)]` added in `tera-spec-tests`, a golden file whose tolerance changed, and growth of `tests/pending.toml` after `scaffold_commit` |
| M3 | pre-commit hook | blocks a commit that stages a protected path unless `.git/protected-unlock` exists, created only by `make unlock-tests REASON="…"` after an interactive confirmation on a TTY |
| M4 | pre-push hook | runs `make verify`; blocks on red |
| M5 | CI job `protected` | recomputes the manifest and compares it with the base branch (`--check --base origin/main`); a diff fails unless the PR has the label `tests-change-approved` |
| M6 | `CODEOWNERS`: `/crates/tera-spec-tests/ /tests/golden/ /xtask/ /.github/ /release-please-config.json @maziazi` | review by the owner |
| M7 | `CONTRIBUTING.md` (tracked) and the local, untracked `AGENTS.md` | an agent never edits protected paths; if a protected test looks wrong it stops and writes a `REVIEW_NOTES.md` entry |
| M8 | optional `PreToolUse` hook in Claude Code, and `chmod a-w` on the protected files | denies edits by that agent; friction only |

**What these controls guard against.** They guard against the implementing agent weakening tests. They do not guard against the owner: with a single committer, CODEOWNERS review and the `tests-change-approved` label cannot be enforced against oneself, and `git commit --no-verify` skips M3. The owner enables the rulesets of §12.7 (V-14) and lets the agent work on branches. Unlocking a protected change needs a commit trailer `Protected-Change: <reason>` and a human-run `cargo xtask protect-tests --update`; nothing in the tooling can prove the caller is human, which is why the update path requires a TTY and an environment variable that agent runs do not receive.

### 12.3 Test-first, then green (one mechanism)

`tests/pending.toml` maps a test id to a task id (`"adversarial_sim::s1_hardcoded_values_rejected" = "T-16"`). A listed test passes only while its body panics; when the feature lands the body stops panicking, `spec_test!` fails the run with "now passes: remove from tests/pending.toml", and the implementer deletes the line in the same commit. CM-03 creates stub functions (`todo!()`) in every crate so pending tests compile and panic as expected. All pending entries are created in CM-06 to CM-08. `cargo xtask protect-tests --update` at CM-08 records the commit in `scaffold_commit` of the manifest (a field, not a git tag, so release-please never sees it), and `--lint` fails if `tests/pending.toml` grows after that commit. No test can be parked without a visible diff in `tests/pending.toml` or the manifest.

### 12.4 Local loop for every iteration

```
make verify         # cargo fmt --check; cargo clippy --workspace --all-targets -D warnings; cargo deny check;
                    # cargo nextest run --workspace; cargo xtask protect-tests --check --lint; cargo xtask gen-schema --check;
                    # sidecar: ruff format --check, ruff check, radon cc, pytest; sqlfluff lint tests/fixtures/sql
                    # when web/ or docs/ changed: npm ci && npm run check && npm run build in web/      (target < 90 s without web [A], unverified-local)
make verify-full    # + docker: PGFINOPS_REQUIRE_DOCKER=1 cargo nextest run --workspace --features integration
make verify-live    # manual: scripts/check_testnet.sh
```

Per task: (1) pick `T-nn`; (2) list the tests it should turn green; (3) implement; (4) `make verify`; (5) delete the passing lines from `tests/pending.toml`; (6) commit through a pull request (§12.7); (7) record evidence in `TASKS.md` (command and date). A task is `verified` only with a recorded run of its own acceptance command; a green full suite is not evidence for one criterion. `T-nn` is the task of commit `CM-nn`; `TASKS.md` may split a task but keeps the prefix.

### 12.5 Commit discipline and plan

Rules: every change enters through a pull request that is squash-merged; the PR title is the Conventional Commit (§12.7); one logical change per PR, about 400 changed lines at most excluding fixtures, generated files, and stubs (state the reason when exceeded); never merge red (CM-06 to CM-08 are green because every new test is pending); no force push to `main`; at least one merged PR per working session and never more than a day of unmerged work. Pushing and opening pull requests need the owner's instruction.

| Commit | PR title (type) | Turns green |
| --- | --- | --- |
| CM-01 | `chore: init workspace, licence, ignore rules, prototypes, fixtures` | — |
| CM-02 | `ci: pipeline on org templates, release-please config, xtask skeleton, hooks` | `protect-tests --check`, `release-check` dry run |
| CM-03 | `feat(core): wire types, error codes, constants, schemas, stub crates` | `tera-core` tests, `gen-schema --check` |
| CM-04 | `feat(sidecar): five-command sidecar, Rust client, FakeSidecar` | `sidecar/tests`, S5-l |
| CM-05 | `feat(skeleton): echo miner, minimal validator round, weights on testnet` | live checks, S6-f; release **v0.1.0** |
| CM-06 | `test(adversarial): seven scenarios, fakes (pending)` | — |
| CM-07 | `test(scoring): formula, dedup, top fraction, EMA (pending)` | — |
| CM-08 | `test: corpus, hash, anonymizer, legacy guard, rest (pending); record scaffold commit` | `no_legacy` |
| CM-09 | `feat(scoring): gate, penalties, raw score` | S2-b/c/d/f, S6-i, formula goldens |
| CM-10 | `feat(scoring): dedup with clusters` | S3-e/f/g, S4-a/c/e/f/g |
| CM-11 | `feat(scoring): top fraction, hotkey-keyed EMA, weight vector` | S4-d, S6-d/e/g/h, S7-k/l; release **v0.2.0** with CM-12 |
| CM-12 | `feat(sql): pg_query guard, index rules, renderer` | S5-a/a2/b, S2-a/e, S1-g |
| CM-13 | `feat(sql): canonical hash and plan-shape hash` | S3-a/b/c/d, S4-b |
| CM-14 | `feat(tasks): family templates, task generator, parameter sampling, lock` | S1-c/d/e/f/i, S7-a to S7-j, `lock` tests |
| CM-15 | `feat(sandbox): image recipe, container runner, executors, measurement` | S5-c/d/e/f/k, parity |
| CM-16 | `feat(validator): evaluator pipeline and equivalence` | S1-a/b/h, evaluator tests |
| CM-17 | `feat(sql): anonymizer and tera-finops CLI` | anonymizer cases (stats export stays stretch) |
| CM-18 | `feat(sql): maintainability gate` | gate tests |
| CM-19 | `feat(miner): axum service, answer cache, strategies` | miner tests |
| CM-20 | `feat(validator): miner client with SSRF limits, round runner` | S5-g/h/i/j, S7-m, round sim |
| CM-21 | `feat(validator): weight setter hardening` | S6-a/b/c; release **v0.3.0** |
| CM-22 | `ci: release assets, GHCR images, x86_64 determinism check, runbook` | `verify-full` on x86_64; release **v0.4.0** |
| CM-23 | `feat(empirical): three-arm harness and results.json` | results schema test |
| CM-24 | `docs: reference pages, whitepaper source, README; chore: 1.0.0 gate` | docs build; release **v1.0.0-rc.1**, then **v1.0.0** |
| CM-25 | `feat(web): Astro scaffold, tokens, routes with fixtures` | `astro check`, build; deploys the first portal |
| CM-26 | `feat(web): benchmarks page, SQL diff panel, estimator` | web state tests |
| CM-27 | `feat(web): network page with live and snapshot modes` | web state tests |

Dates `[A]`: CM-01 to CM-05 by 2026-12-18; CM-06 to CM-08 by 12-19; CM-09 to CM-16 by 12-22 (16 PRs, meeting G-5); CM-17 to CM-22 by 12-31; CM-23 by 01-04; CM-24 by 01-08; CM-25 to CM-27 interleaved from 12-23 so the portal is live before the 01-08 deck draft.

### 12.6 Calendar, deliverables, hosting

| Date | Work |
| --- | --- |
| 2026-12-12 | spec v3, decisions D1–D28 |
| 12-13 → 12-18 | wallets; register the subnet on `test` (dry run first); read stake and permit rules (R-01); CM-01 to CM-05; release v0.1.0 |
| 12-14 → 01-05 | ≥5 interviews with DBAs or database engineers (owner), before the pitch deck is written `[A]` |
| 12-19 | CM-06 to CM-08, `scaffold_commit` recorded |
| 12-22 | CM-09 to CM-16; release v0.2.0; HackQuest Checkpoint #2 closes (14–22 Dec `[R]`) |
| 12-23 → 01-05 | testnet soak run with 1 validator and ≥3 miners; CM-17 to CM-22; releases v0.3.0 (12-31) and v0.4.0 (01-03); organizer holiday 23 Dec – 3 Jan `[R]` |
| 01-02 → 01-05 | empirical runs (§13.3) |
| 01-06 → 01-08 | README table, pitch deck draft; release v1.0.0-rc.1 |
| 01-09 → 01-10 | demo video (the source asks for 3–5 minutes; HackQuest says "video or live walkthrough" `[R]`) |
| 01-11 | release gate, v1.0.0 |
| 01-12 22:59 WIB | submission closes (23:59 UTC+8) |
| 01-12 → 01-19 | keep subnet, miners, validator, and portal live until the announcement (the source says judging ends 01-16; HackQuest announces 01-19 `[R]`) |

Hosting (D27): the three demo miners run on free always-on x86_64 VMs with public IPs, from 12-23 to 01-19: two Oracle Cloud Always Free AMD micro VMs (1/8 OCPU, 1 GB) and one Google Cloud e2-micro (US region, 1 GB) `[D]`. Whether 1 GB fits the Rust miner plus the Python sidecar is `[U]` (measure in T-31). The validator needs outbound connections only (miners and chain RPC), so it runs on the owner's machine (`arm64`, Docker 4 CPU and 6 GB `[V]` 2026-12-12), which deviates from the `x86_64` requirement. The family lock pins `arch` and the sandbox image digest and validators refuse a mismatch (R-15), so an arm64 validator needs a `linux/arm64` sandbox image and a separate testnet lock with `arch=arm64` (the Python prototype of P-05 already ran natively on arm64 `[V]`); the alternative is the amd64 image under emulation, whose timing is not measured (R-26). Both are recorded in `docs/FINDINGS.md`. A small paid x86_64 VPS is the fallback if the judges require `x86_64` (price not verified). The laptop must stay awake and online for the whole window; a missed round costs weight updates (R-25). The portal runs on Cloudflare Workers static assets in the `maziazi-labs` account through the org template `cd-frontend` (§12.7). The LLM budget is `LLM_BUDGET_USD=0` (D28): free tiers only. Demo miners run under **distinct coldkeys**: miners that share a coldkey form one dedup cluster and only one earns full credit (§7.5, D4); testnet registration costs τ1.0 per hotkey today `[V]`. `serve-axon` needs an endpoint reachable by validators; whether the chain accepts a private or loopback IP is `[U]` unverified-live (§11.5).

### 12.7 Versioning, releases, and CI/CD (decisions D18, D21)

The organisation already provides the machinery: reusable workflows and composite actions in `maziazi-labs/ci-templates` (tags up to `v1.5.0`; `secret-scan`, `pr-title`, `ci-universal`, `ci-gate`, `cd-versioning` on release-please, `cd-docker`, `docker-publish`, `cd-frontend`) and a `VERSIONING.md` standard `[V]` (read on 2026-12-12). This repository reuses them and adds rules; it does not fork them. Findings go to `docs/FINDINGS.md` the day they are found.

| # | Rule |
| --- | --- |
| V-1 | **One version for the repository** (Rust workspace, sidecar wheel, web package, images), SemVer 2.0.0. Before 1.0 it is `0.MINOR.PATCH`. `SCORING_VERSION` is a separate integer (V-7). |
| V-2 | **Conventional Commits** in every PR title and commit (`feat fix perf refactor docs test ci build chore revert`, lowercase subject, no `(#n)`); `pr-title.yml` enforces it. PRs are **squash-merged**, one PR = one commit; `Closes #n` goes in the body. |
| V-3 | **release-please owns versions.** Nobody edits version fields, `CHANGELOG.md`, `.release-please-manifest.json`, or tags by hand. The CI job `no-manual-version` (`cargo xtask no-manual-version`) fails a PR that changes those fields unless the head branch is release-please's. |
| V-4 | `release-please-config.json` uses `release-type: simple` and `extra-files`: `{type: toml, path: Cargo.toml, jsonpath: $.workspace.package.version}`, `{type: toml, path: sidecar/pyproject.toml, jsonpath: $.project.version}`, `{type: json, path: web/package.json, jsonpath: $.version}` `[D]` (updater types documented by release-please). `Cargo.lock` lists the workspace crates' versions; whether the Release PR keeps `cargo build --locked` green is `[U]` unverified-local and is checked in CM-02, with a fallback job that runs `cargo update --workspace` on the Release PR branch (needs a token that can trigger CI). |
| V-5 | **Tags** are `vMAJOR.MINOR.PATCH` or `…-rc.N`, created only by release-please. No other tag is created or moved. Image tags are immutable; `latest` moves only on release. |
| V-6 | **Pre-1.0 bumps:** `feat` → MINOR, `fix` and `perf` → PATCH, `feat!`/`fix!` → MINOR (not MAJOR); other types do not release. `1.0.0-rc.1` and `1.0.0` come only from a `Release-As:` footer on the gate commit `[U]` (prerelease versions through `Release-As` verified in CM-02). |
| V-7 | **Scoring contract.** A `feat`, `fix`, or `perf` PR that changes any consensus path — `crates/tera-scoring/src/**`, the gate rules of §9.3, `crates/tera-tasks/src/**` (specs, sampling, lock), the canonical and plan-shape hash of §9.5, the `node_count` computation, `crates/tera-sandbox/src/**` (image recipe, container flags, measurement), or `crates/tera-validator/src/evaluator.rs` — must raise `SCORING_VERSION` by 1 and update `scoring_version` in `tests/golden/scoring_golden.json` (protected path, M3 and M5) and `docs/incentive-mechanism/`. `cargo xtask scoring-version-check` enforces it from the PR title and the diff. |
| V-8 | **Chain coupling.** The validator passes `version_key = SCORING_VERSION`. At every release that raises it, the owner runs `btcli tx set-hyperparameter --name weights_version --value <N> -n test -w <owner>` (the command accepts `weights_version` `[V]`); the chain rejects a lower key `[D]`, and a validator refuses to start when the chain value is higher than its own (§6.6). |
| V-9 | **Wire compatibility.** A change that breaks `schema_version` or the sidecar `v` is `feat!` and bumps that number. `cargo xtask gen-schema --check` fails when generated JSON Schemas differ from the committed ones. |
| V-10 | **Docs travel with code.** A PR that changes `crates/tera-cli/src/**`, `crates/tera-scoring/src/**`, or `crates/tera-core/src/wire.rs` must change `docs/**` in the same PR unless it carries the label `docs-not-needed`. `astro check` and `astro build` must pass when `web/**`, `docs/**`, or `benchmarks/*.json` change. |
| V-11 | **Release train.** A Release PR is merged only when `cargo xtask release-check <version>` passes the gate of its row; a failed gate is a decision to wait, not to waive. A date may slip once per row; the slip and its reason go to `docs/FINDINGS.md`. |
| V-12 | **Artifacts per release (D18).** GitHub Release assets: `tera-validator`, `tera-miner`, `tera-finops` as `x86_64-unknown-linux-gnu` tarballs with SHA-256 files, and `tera_sidecar-<version>-py3-none-any.whl`. GHCR images, `linux/amd64` only, built on the hosted `ubuntu-24.04` runner: `ghcr.io/maziazi-labs/tera-subnet:<version>` and `…/tera-subnet-sandbox-<family>:<version>`, re-tagged from the digests already recorded in `crates/tera-tasks/lock.json`; nothing is built or measured after `release_created` (§8.8). `aarch64-apple-darwin` binaries and `linux/arm64` images are stretch `[U]`. Users and validators never compile `pg_query`'s C code. |
| V-13 | **Pinning.** This repository pins the org workflows to an exact tag (`…@v1.5.0`), not to the floating `@v1`, because a bad template release would break a judged repository (`EXTENDING.md` recommends this for critical repositories); bump deliberately. |
| V-14 | **Rulesets** (the repository is public, so they are enforced on the Free plan `[U]` verify in CM-02): `main` requires a pull request, the single required check `ci gate`, linear history, squash merge only, no force push; `v*` tags may be created only by the release bot. |
| V-15 | **Secrets and tokens.** The org setting "Allow GitHub Actions to create and approve pull requests" must be on for release-please (it was needed on the test repositories). Cloudflare credentials `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID` are installed with `pbpaste | tr -d '[:space:]' | gh secret set NAME --repo maziazi-labs/tera-subnet`, never through chat, with the expiry date written in `docs/FINDINGS.md`. |
| V-16 | **Rollback.** A bad release is fixed forward: a `revert:` PR, then a patch release. Tags are never deleted; image digests recorded in `lock.json` are never reused. |

**Pipeline (`.github/workflows/pipeline.yml`).** One workflow, one required check. It does not use workflow-level `paths-ignore`, because a required check that is skipped by path filtering stays pending forever (organisation finding); a `changes` job computes path filters and the other jobs use job-level `if`.

| Job | Trigger | Content |
| --- | --- | --- |
| `secrets`, `title` | every PR and push | org `secret-scan` and `pr-title` |
| `changes` | every PR and push | path filters: `rust` (`crates/**`, `Cargo.*`, `xtask/**`), `sidecar`, `web` (`web/**`, `docs/**`, `benchmarks/*.json`) |
| `rust` | `rust` changed | fmt, clippy, deny, nextest on `ubuntu-24.04` |
| `sidecar` | `sidecar` changed | ruff, radon, pytest |
| `protected`, `no-manual-version`, `scoring-version`, `schema`, `docs-guard` | every PR | the xtask checks of §12.2 and V-3, V-7, V-9, V-10 |
| `integration` | push to `main`, or PR label `integration` | Docker, `--features integration` |
| `web` | `web` changed | `npm ci`, `astro check`, `astro build`, link, contrast, and em-dash checks |
| `ci gate` | always (`if: always()`) | org composite `ci-gate` over every job above; the only required check |
| `versioning` | push to `main` | org `cd-versioning` (release-please) |
| `release-assets`, `images` | `versioning` reports `release_created` | binaries and wheel to the GitHub Release; GHCR images (V-12) |
| `web-deploy` | PR (preview) and push to `main` (production), when `web` changed | org `cd-frontend` with `working-directory: web`, health check on the deployed URL |

Release PRs and PRs created with `GITHUB_TOKEN` do not start CI, so release-dependent jobs chain inside this one workflow on `needs.versioning.outputs.release_created == 'true'`, not on `on: release`.

**Release train `[A]`.**

| Version | Target | Gate (`cargo xtask release-check` runs the command column) |
| --- | --- | --- |
| v0.1.0 | 2026-12-18 | `scripts/check_testnet.sh --skeleton`: signed validator→miner round trip through two sidecars, one `set_weights` accepted on `test` |
| v0.2.0 | 12-22 | `cargo nextest run -p tera-scoring -p tera-sql`; the pending lines of CM-09 to CM-13 are deleted |
| v0.3.0 | 12-31 | `make verify-full` green; a local round with a real container and two miners finishes with a round record |
| v0.4.0 | 01-03 | `scripts/check_testnet.sh --soak`: ≥10 rounds, ≥3 miners, revealed weights |
| v1.0.0-rc.1 | 01-08 | README evidence table, portal deployed, release assets and GHCR images built |
| v1.0.0 | 01-11 | all of the above on the release commit, `docs/FINDINGS.md` current, no pending entry left for a Must item |

---

## 13. Economics, market, and evidence

### 13.1 Money flows

| Flow | Status |
| --- | --- |
| On-chain emission per tempo: owner 18 %, miners ≈41 %, validators and their stakers ≈41 %; the owner can retune the split within bounds once a week | `[D]` `bittensor.com/docs/guides/subnets` |
| A subnet's share of network emission follows the moving average of its alpha price | `[D]` same page and `releases/v431-upgrade` |
| Subnet registration: the whole lock goes into the subnet's pool and is not refundable. Live: testnet τ1.0, mainnet τ178.9 | `[V]` `btcli query subnet-registration-cost`, 2026-12-12 |
| Customer revenue in USD is **off-chain** (subscriptions, API, bounties). "Gamma" credits pay the operator nothing on chain | `[R]` `bittensor.com/docs/guides/gamma` |
| Buy-and-burn is an owner policy, not a protocol feature. `btcli tx stake-burn --netuid N --amount-tao X [--limit-price]` buys the subnet's alpha with TAO from the signing coldkey and burns it; the swap is all-or-nothing with a default 5 % rate tolerance and fails on the root subnet | `[V]` `--help` on 11.3.11 |
| About 14 subnets run revenue-funded buybacks (Engy SN53 reportedly 100 % of revenue); the funding source is not provable on-chain, so publish the transaction hashes together with the off-chain invoices as receipts | `[R]` |
| External revenue across the ecosystem is estimated at $28–35M a year, about 9–12 % of token incentives; 78–82 % comes from compute subnets | `[R]` SubConnect estimate |

Consequence for the pitch: emission alone does not make a subnet self-sustaining. The claim to make is that revenue is off-chain, that a buyback can be done with the command above, and that receipts are published. Whether customers pay is a hypothesis (§13.2).

### 13.2 Positioning and pricing hypotheses

Market `[R]`: pganalyze $149 per server per month; Basira $29 per database per month; Dexter and the Supabase `index_advisor` are free; EverSQL has a free optimizer (now part of Aiven). No analogue of "$49–$299 per repository" was found by the research pass, and pricing there is per server or database. Index advice is already available free. Whether **rewrites verified for equivalence, with a measured I/O reduction** are worth paying for is not established: the same pass found agentic rewriters that reach near-complete equivalence on TPC-H (§13.3), so this is hypothesis H0, to be tested with the interviews of §12.6.

Hypotheses to test, none of them facts: H1 price per database with an optional success fee (a share of verified monthly savings); H2 free for public open-source repositories as cold start; H3 enterprise bounties for large monorepos.

### 13.3 "Why Bittensor" evidence (README, goal G-4)

Reported literature `[R]` (re-verify each number and URL before quoting): LLM-R2 (VLDB 2025, vol. 18, p. 53) found LLM-only rewrites often invalid; QUITE (arXiv 2506.07675) reports about 100 % equivalence on TPC-H with equivalence checks inside an agent loop; a CIDR 2026 paper (p. 33, Narasayya et al.) reports about 37 % of more than 3,100 LLM rewrites verifiably equivalent; LITHE (EDBT 2026) reports about 1.8× speed-up on JOB. The research pass found no study that measures Buffer I/O. A single agent with an `EXPLAIN` loop already performs well in these reports, which weakens the claim that competition is necessary.

Experiment. Pre-register the two Must tasks and the budgets in `benchmarks/empirical/PLAN.md` before running. Three arms at equal total token budget: (1) one LLM call; (2) one agent running the §6.8 loop; (3) N miners (N = 5 and 10) running arm-2 strategies, best of N by score. Report per arm: percent of answers that are equivalent, median and p90 Buffer I/O reduction, and cost. Decision rule `[A]`: arms 2 and 3 are "approximately equal" when their median reductions differ by less than 5 percentage points and the 95 % bootstrap confidence intervals overlap. If so, position the subnet's advantage as the **deterministic verification market**, not as "competition is required". The harness is the subcommand `tera-finops empirical` (CM-23); it writes `benchmarks/empirical/` and the summary `benchmarks/results.json`, which the portal reads (§5.7).

### 13.4 USD estimator

The production estimator is deferred to Phase 1.5 (§14). The portal's `/benchmarks` page may show an **illustrative calculator** (Should): the visitor enters runs per day, cache-miss ratio, and a price per million I/O; the page multiplies the reduction in `shared_read` measured in the reference benchmark and shows a **range** (the factor 0.5 on the low side is `[A]`) next to the sentence "estimate based on the stated inputs; actual results depend on the production workload". The reference prices (for example an AWS RDS `db.r6g.xlarge` with gp3 storage, Aurora Standard $0.20 per million I/O `[R]`) are inputs with a source link, not claims. The page must not present a single figure as a promise.

---

## 14. Deferred scope (Phase 1.5 and later)

Nothing here is normative, implemented, or tested in the MVP. Each item lists what must exist before it is built, and its acceptance criterion.

| Item | Requirement before building | Acceptance criterion when built |
| --- | --- | --- |
| Customer job path (`POST /v1/jobs`, `GET /v1/jobs/{id}`) | defined link to rounds: jobs must **not** change miner weights in the MVP (otherwise an attacker-controlled customer could farm score with easy jobs); a job queue with a TTL (24 h) and `job_id` as UUIDv4; customer allow-list file format (list of SS58 hotkeys); typed `budget` and `assumptions` models | an end-to-end test with a toy schema, 2 fake miners, and a signed customer request returns a verified solution |
| Synthetic data from statistics | `ColumnStats` extended with `reltuples`, `relpages`, primary and foreign keys, uniqueness; an algorithm and module (`synth/`) that generates data matching the strict export of §9.2 | generated data reproduces the exported `n_distinct` and `null_frac` within 5 %; the plan of a test query matches the plan on the source data |
| Equivalence on customer data | the claim is "tested equivalent on N synthetic instances and M parameter sets", never "proof"; a human reviews every PR | PR text contains that wording |
| PR builder (in `tera-finops`) | de-anonymisation of rewrite and `CREATE INDEX CONCURRENTLY`; no auto-merge | a generated PR on a fixture repository passes `make verify` |
| USD estimator | `Δreads_month = (R0 − R) × scale × runs_per_month × miss_ratio`, with `scale = production relpages / sandbox relpages` of the touched tables and only the `shared_read` share of the saving counted; `runs_per_month` from `pg_stat_statements.calls`; `miss_ratio` from `pg_stat_database` (`blks_read/(blks_read+blks_hit)`, floor 0.5 %); `price_per_io` from configuration (Aurora Standard $0.20 per million I/O `[R]`); the result is always a range with the factor 0.5 on the low side tagged `[A]` | the output contains `assumptions` and the PR labels it "estimate"; a unit test reproduces a hand-computed example |
| Held-out private tasks (`TaskSource`) | a generator of new dataset families outside the four pinned images; the per-round generator over the four images is normative in §10.4 | a generated task of the new family passes the draw probe (§10.4) and the family lock (§8.5) |
| Python code optimizer, GitHub App, Python-to-Rust migration of customer code, TEE | Appendix B | not scheduled |

---

## 15. Risks, decisions, unverified items

### 15.1 Risks

| ID | Risk | Mitigation |
| --- | --- | --- |
| R-01 | A testnet validator needs a permit and stake `[U]`; no organizer help 23 Dec – 3 Jan `[R]` | read the `StakeThreshold` and permit rules and register a dry run in the week of 2026-12-13; obtain a parent hotkey for `set-children`; run own validator and 3 miners |
| R-02 | Miners converge on one solution while the task is the same within a round | new task every round (§10.4); skip the EMA update when no miner is eligible (§7.6) |
| R-03 | `ANALYZE` sampling changes planner cost on every run `[V]`; sampling-driven plan flips not reproduced, not refuted | `default_statistics_target=10000` baked in the image, tables ≤ 2M rows, warm-up, stability check, family lock and per-round anchor self-test (§8.4, §8.5, §9.7) |
| R-04 | Baseline wall time at SF 0.1 on 1 CPU is unmeasured `[U]` unverified-local | `lock-task` rule (§8.5); change SF if it fails (D6) |
| R-05 | TPC licence may forbid a published image with generated data `[U]`; IMDb data is non-commercial | locally built image for TPC-H tasks; synthetic JOB-like schema (§10.1) |
| R-06 | Sandbox throughput | 60 s budget, two concurrent containers, cap of 16 candidates per round, ≤ 8 testnet miners (§3.2) |
| R-07 | Rewrite patterns are memorisable | §10.2: answers change every round through `PUBLIC_SEED` and `RESULT_SEED`; pattern knowledge is the rewarded skill; the catalog is public by design |
| R-08 | "No SQL subnet found" is not proof that none exists | check taostats manually before the pitch |
| R-09 | The LLM-rewrite literature may undercut "competition is required" | run §13.3 as pre-registered; change the claim if needed |
| R-10 | Docker on macOS (Colima) differs from Linux | the validator uses `docker exec`, no socket mount; Linux x86_64 CI is the reference |
| R-11 | Hosting: validators must reach miners; private or loopback IPs in `serve-axon` may be rejected `[U]`; Oracle may refuse the account or lack capacity, and idle free VMs can be reclaimed `[D]` | miners on public IPs of free VMs (§12.6, D27); a paid x86_64 VPS is the fallback; check reachability from an outside network in T-31 |
| R-12 | Validator state (the EMA) is local to each validator; a new validator starts at 0 | `ema.json` persists across restarts and `ema_cold_start = true` is recorded in the next round record (§6.10); no champion state exists (D29) |
| R-13 | Dedup lottery limitations (§7.5): lottery rank, cluster bridging, per-hotkey tickets, multi-coldkey operators | accepted by D3/D4; "one ticket per coldkey" is the recorded alternative |
| R-14 | The index-ratio region 0.25–1.0 stays exploitable (§7.4) | 3-index limit and soft penalty; revisit after testnet data |
| R-15 | Cross-architecture determinism (x86_64) is not shown; the lock pins `arch` | CM-22 runs the determinism check on x86_64; validators refuse an `arch` mismatch |
| R-16 | Non-code deliverables (video, deck, interviews, submission form) are 45 % of judging weight by the source rubric (Market 15, Suitability 10, Scalability 10, GTM 10) but have no code task | calendar in §12.6; owner owns them |
| R-17 | One EMA per hotkey has less smoothing than per-tier EMAs when there are few miners | accepted; recorded by D29 (tiers removed) |
| R-18 | **Schedule risk of the Rust port.** The evidence for the guard, hash, and anonymizer comes from Python prototypes; the Rust versions must reproduce it, and `pg_query::deparse` coverage for the anonymizer is untested `[U]` | the frozen JSON fixtures are the acceptance tests; CM-12, CM-13, CM-17 are the first items of the guard track; if CM-17 slips, the anonymizer drops to Stretch (§1.2 de-scope order) |
| R-19 | `pg_query 18.1.0` embeds the PostgreSQL 18 grammar while the sandbox is 16; the build needs a C toolchain and possibly `protoc` `[U]` | §6.3 consequences; build on the hosted runner; CM-02 builds `tera-sql` on `ubuntu-24.04` before any feature work |
| R-20 | release-please with several languages: `Cargo.lock` and prerelease versions (`1.0.0-rc.1`) may not behave as assumed `[U]` | CM-02 runs a dry release on a scratch branch; fallbacks in V-4 and V-6 |
| R-21 | Astro 7.5 needs Node ≥ 22.23.4; the org template's default container is `node:22-bookworm-slim` `[U]` | pass `container-image` explicitly after checking the tag; recorded in `docs/FINDINGS.md` |
| R-22 | The sidecar is a single point of failure for authentication and weights | supervised restart with back-off (§5.6); the miner answers 503 `SIDECAR_UNAVAILABLE` and never accepts an unauthenticated request (S5-l); a missed round only skips one weight submission |
| R-23 | Branch rulesets on the Free plan may not be enforced `[U]` | verify in CM-02 by pushing a rejected change to a scratch branch protected by the same ruleset; otherwise rely on the required check and owner discipline |
| R-24 | The reference portal document uses wording that conflicts with this specification (C-23 to C-28) | `FRONTEND_SPEC.md` carries the corrected wording; a CI check scans `docs/` and `web/` for `Finney Testnet`, `X-BT-`, and `ratchet` |
| R-25 | The validator runs on the owner's laptop (D27): sleep, network loss, or reboot stop rounds and weight updates for the window 12-23 to 01-19 | disable sleep while the validator runs, run it under a supervisor that restarts it, and log missed rounds; move to a paid x86_64 VPS if more than a few rounds are missed |
| R-26 | An arm64 validator conflicts with the `x86_64`-only release assets and the lock that pins `arch` (V-12, R-15); the amd64 image under emulation may exceed the 2,000 ms anchor limit and `statement_timeout` | build a `linux/arm64` sandbox image for the testnet lock only (separate `lock.arm64.json`, never mixed with the x86_64 lock); measure the emulated amd64 option once before choosing; mark results from the arm64 lock as such in `results.json` |

### 15.2 Owner decisions

| # | Decision | Status |
| --- | --- | --- |
| D1 | Include temp blocks in R (C-05) | confirmed 2026-12-12 |
| D2 | Hard cap `index_ratio > 1.0 ⇒ G=0`, at most 3 new indexes (C-06) | confirmed 2026-12-12 |
| D3 | Deterministic lottery order for dedup instead of arrival order (C-07); inside a cluster the first is a lottery, not the original author | confirmed 2026-12-12; re-confirmed after review (D12) |
| D4 | Coldkey grouping in dedup (C-08) | confirmed 2026-12-12; re-confirmed after review (D12) |
| D5 | Strict stats export (C-09) | confirmed; implementation is stretch |
| D6 | Default SF 0.1; JOB-like synthetic schema in place of IMDb (C-10, C-11) | confirmed; **the final SF waits for the baseline wall-time measurement** |
| D7 | Power-normalisation, not softmax (C-13) | confirmed; tiers removed by D29 |
| D8 | Public repository from the start; CODEOWNERS handle | confirmed; handle `@maziazi` (the GitHub account logged in on the development machine `[V]`) **to be confirmed** |
| D9 | The anonymizer masks string operands of JSON operators | confirmed |
| D10 | Hidden sets and dedup order derive from the hash of a finalized block after the deadline (C-20) | confirmed 2026-12-12 |
| D11 | Fixed anchor baseline; champion published as a reference; copies earn 0; plateau rule (C-19) | superseded by D29 (champion, copy rule, plateau removed) |
| D12 | Keep D3 and D4 unchanged after the review findings; accept the limitations of §7.5 | confirmed 2026-12-12 |
| D13 | Keep three tiers with per-tier EMA despite two reviewers' advice to use one ranking (§7.6) | superseded by D29 (one ranking, one EMA per hotkey) |
| D14 | One container per candidate from an image with baked data, writable root filesystem (§8.1) | confirmed 2026-12-12 |
| D15 | Anonymizer is a standalone CLI; no per-epoch salt; customer path deferred (C-17) | confirmed 2026-12-12 |
| D16 | Rust is the main process; the Python sidecar speaks five JSON-Lines commands over a Unix socket and holds no business logic (§5.6) | confirmed by the owner 2026-12-12 |
| D17 | `pg_query` is the only SQL parser; the Python prototypes are frozen, their cases exported to JSON; no `sqlparser` (§6.3, C-25, C-26) | confirmed by the owner 2026-12-12 |
| D18 | Releases: GitHub Release assets plus GHCR images, `linux/amd64`, built on GitHub Actions (V-12) | confirmed by the owner 2026-12-12 |
| D19 | Monorepo layout `crates/ sidecar/ packages/ docs/ web/ benchmarks/` with docs-as-code (§4, V-10) | from the owner's reference document |
| D20 | Languages: Rust for the backend, Python only in the sidecar, TypeScript for the portal (Astro, Starlight, React, Tailwind v4, Cloudflare Workers static assets); no Go; no Solidity in the MVP | from the owner's messages |
| D21 | Versioning and release rules V-1 to V-16, one repository version, release-please, `SCORING_VERSION` coupled to the chain's `weights_version` (§12.7) | confirmed by the owner 2026-12-12 |
| D22 | AI-context files untracked via `.gitignore`; `README.md`, `Dokumentasi.md`, `docs/` tracked; enforceable rules live in tracked `CONTRIBUTING.md` and CI | from the owner's reference document; consequences for M7 accepted by the author |
| D23 | Names: repository `tera-subnet`, crates `tera-*`, binaries `tera-validator`, `tera-miner`, `tera-finops`, sidecar `tera-sidecar` / `tera_sidecar` | repository name confirmed (the owner created it); crate, binary, and sidecar names **proposed by the author; to confirm** |
| D24 | The runtime maintainability gate is Rust (counts and two rules); `sqlfluff` only in CI | confirmed by the owner 2026-12-12 (follows D16 and D17) |
| D25 | Task specs in TOML and the lock in JSON under `crates/tera-tasks` | confirmed by the owner 2026-12-12 |
| D26 | Rust spec-test harness (`spec_test!`, `cargo nextest`, `proptest`) and `cargo xtask` instead of Python scripts (§11, §12) | confirmed by the owner 2026-12-12 |
| D27 | Hosting at zero cost: three miners on free x86_64 VMs (two Oracle Always Free AMD micro, one GCP e2-micro); validator on the owner's `arm64` machine with the deviation recorded; paid x86_64 VPS only if the judges require it (§12.6, R-11, R-25) | confirmed by the owner 2026-12-12 |
| D28 | Empirical harness (§13.3) at `LLM_BUDGET_USD=0`: Gemini API free tier as primary and Groq free plan as fallback, run as a manually dispatched GitHub Actions workflow on a hosted x86_64 runner; one model for all three arms; model id, provider, date, and runner architecture recorded in `results.json`; free-tier content may be used by the provider, so only synthetic data and open-source queries are sent | confirmed by the owner 2026-12-12 |
| D29 | One generated task per round from `PUBLIC_SEED` and a draw index over the four fixed dataset images; champion, copy rule, plateau, and tiers removed; one moving average per hotkey; `OptimizeRequest.champion` stays optional and always empty for wire version 1 compatibility (§10.4, §7) | from issue #135, 2026-12-26 |

Open owner inputs: D6 scale factor (needs a measurement), D8 handle, confirmation of the crate, binary, and sidecar names in D23, interview schedule (§12.6).

### 15.3 Unverified items (feed `TASKS.md`)

`unverified-live`: testnet `StakeThreshold` and validator permit; `min_allowed_weights` of the new netuid; activation delay for `start-call`; `serve-axon` argument names and acceptance of private IPs; `client.subnets.metagraph` and `client.weights.*` inside the sidecar; semantics of `client.block` and `client.finalized_block`; the first timelocked `SetWeights` and its reveal; Free-plan ruleset enforcement (R-23).

`unverified-local`: `pg_query` build requirements and `deparse` coverage; lexer decoding of `U&"…"` names; container timing at 1 CPU and under the 1 GB limit with real tasks; the per-candidate budget of 40 s; anchor wall time at SF 0.1; row counts of the five templates and their inefficiency variants on generated data; the Rust maintainability gate; determinism on x86_64; whether a published TPC-H image is permitted; release-please behaviour with `Cargo.lock` and prerelease versions; Node version of the CI container for Astro 7.5; the wall-time target of `make verify`.

---

## 16. Sources and verification log

**Fetched on 2026-12-12 (`[D]` or `[V]` as marked):**

- Bittensor docs: `https://www.bittensor.com/docs/migration`, `/docs/guides/signed-requests`, `/docs/guides/validating`, `/docs/guides/subnets`, `/docs/guides/mining`, `/docs/tx/register-subnet`, `/docs/hyperparameters/commit-reveal-weights-enabled`, `/releases/v431-upgrade`.
- PostgreSQL 16: `https://www.postgresql.org/docs/16/sql-explain.html`, `/using-explain.html`.
- JOB: Leis et al., VLDB 2015, `https://www.vldb.org/pvldb/vol9/p204-leis.pdf`.
- `pg_query.rs` README (fingerprint options, normalize, deparse, PostgreSQL 18 defaults): `https://github.com/pganalyze/pg_query.rs`.
- Parser benchmark: `https://sql-ast-benchmark.luca.phd` (`[R]` for the figures); Databend discussion `https://github.com/databendlabs/databend/discussions/19485` (source of the 28.7–30.1 % figure, `[R]`).
- Organisation CI/CD: `maziazi-labs/ci-templates` at tag `v1` (`VERSIONING.md`, `EXTENDING.md`, workflows `ci-universal`, `cd-versioning`, `cd-frontend`, `cd-docker`, `pr-title`, `secret-scan`, composite `ci-gate`), read through the GitHub API `[V]`; release-please configuration (`extra-files`) from `https://github.com/googleapis/release-please/blob/main/docs/customizing.md`.
- Registries: crates.io API and npm registry, latest versions on 2026-12-12 `[V]`; PyPI index for `bittensor` `[V]`.
- Repository state: `maziazi-labs/tera-subnet` was public and empty (no default branch, no licence) `[V]`; the licence text was fetched from the GitHub licences API and written to `LICENSE` `[V]`.
- Source documents: `https://docs.google.com/document/d/1MHyt-EpSJ_AZXItjZuAHhpOc3CjovwdG3wh_O_fWMHg` (subnet specification, text saved as `egm-review/context/source_google_doc.txt`); `https://docs.google.com/document/d/1IFecqhzvLRUuyMv-1tMrekfVE-otVo24vnrVnIlTIAg` (frontend, docs-as-code, and monorepo reference, owner-provided).

**Reported by a research pass, not re-checked (`[R]`):** HackQuest page `https://hackquest.io/en/hackathons/2026-Bittensor-Global-Hackathon` (dates, checkpoint, announcement, holiday); LLM-R2 `https://www.vldb.org/pvldb/vol18/p53-yuan.pdf`; QUITE `arXiv:2506.07675`; CIDR 2026 `https://cidrdb.org/cidr2026/papers/p33-narasayya.pdf`; E3-Rewrite (EMNLP 2026), LITHE (EDBT 2026), GenRewrite (`arXiv:2403.09060`); Dexter `https://github.com/ankane/dexter`; AWS Aurora pricing `https://aws.amazon.com/rds/aurora/pricing`; pganalyze, Basira (`usebasira.com`), and EverSQL pricing pages; SubConnect and CryptoBriefing revenue figures; `https://www.bittensor.com/docs/guides/gamma`; `https://www.bittensor.com/docs/tx/stake-burn`; TPC fair-use text.

**Executed on 2026-12-12 (`[V]`), scripts under `tooling/prototypes/`:**

| Check | Result | Script or command |
| --- | --- | --- |
| latest `bittensor` on PyPI | 11.3.11 | `pip index versions bittensor` |
| v10 classes absent, v11 intents present | `Axon/Dendrite/Synapse/Keypair` absent | `python -c "import bittensor as bt; print(hasattr(bt,'Axon'))"` (inline) |
| documented `btauth/1` golden payload | byte-identical | `bittensor/signed_demo.py` |
| FastAPI signed round trip, 7 cases | table in §2.4 | `bittensor/e2e_sign.py` |
| 10 `btcli` commands | all present | `btcli <cmd> --help` (inline) |
| subnet registration cost | τ1.0 (`test`), τ178.9 (`finney`) | `btcli query subnet-registration-cost -n <net> --json` |
| scoring golden values | §7.3 (cases A–G) | `bittensor/golden.py`; fixture `tests/golden/scoring_golden.json` |
| SQL guard, 46 prototype queries | no bypass | `sql/sql_guard.py`, `sql/test_guard.py`; frozen in `tests/golden/sql_attack_corpus.json` |
| anonymizer and canonical hash prototypes | round trip, hash recipe | `sql/sql_anon.py`, `sql/test_anon.py`; frozen in `tests/golden/canonical_hash_vectors.json`, `anonymizer_cases.json` |
| EXPLAIN determinism regimes A/B/C | §9.7 | `postgres/pg_determinism.py` |
| five task queries plan on PostgreSQL 16.16 with empty tables | pass | `postgres/benchmark_queries_check.sql`, `postgres/benchmark_q18_with_date_param_check.sql` |
| baked-data image, container isolation, `--read-only` failure | §8.1 | `sandbox_image/Dockerfile`, `sandbox_image/run.py` |
| two-pass profiler | Appendix B | `profiler/profiler_2pass.py` |
| crates.io search: no `bittensor` crate; `bittensor-rs 0.1.1` third-party | §1.5 | crates.io API |
| fixture export | 49 query cases, 13 index cases, 4 equal groups, 5 anonymizer cases, 7 scoring cases | `scratchpad/export_fixtures.py` (one-off; not kept in the repository) |

---

## Appendix A. Task definitions

The four dataset families and the five reference templates are defined below. The generator of §10.4 builds each round's `TaskSpec` from these catalogs: `task_id`, `family`, `draw_index`, `dataset_id`, `ddl` (list), `query` (with `$n`), `param_specs`, `param_domains`, `result_order`, `columns` (list of `ColumnSpec`), `min_result_rows`, `statement_timeout_ms`, `allowed_functions`, `template_id`, and `inefficiency`. `crates/tera-tasks/lock.json` holds one entry per family with the image digest, `postgres_version`, `arch`, `statement_timeout_ms`, and `allowed_tenants` for `django`; `R0`, `C0`, and `L0` are measured per round for the generated anchor (§8.4). All queries below were parsed and planned by PostgreSQL 16.16 against empty tables of these schemas `[V]` (`tooling/prototypes/postgres/benchmark_queries_check.sql`, `benchmark_q18_with_date_param_check.sql`). Row counts and result sizes on generated data are `[U]` unverified-local until the family lock is measured.

Every dataset image holds two databases with the same schema: `main` (seed A) and `alt` (seed B). Synthetic generators call `SELECT setseed(0.42)` for `main` and `setseed(0.77)` for `alt` in the loading session. Identifiers that must be stable across builds use `md5(g::text)::uuid` instead of `gen_random_uuid()`.

Parameter domains: `choice` (finite list), `text_template` (a choice wrapped in a pattern, e.g. `'%' || word || '%'`), `int_range`, `date_range`, and `date_window` (a joint domain for two date parameters; `name` is written `from+to`, with `start_min`, `start_max`, `span_min`, `span_max`). Registration requires `domain_size × average anchor result bytes ≥ 4 × max_sql_bytes` (§8.5), so that a table of all answers does not fit into a solution.

### A.1 `tpch_q09_profit_measure` (family `tpch`)

- **Schema:** standard TPC-H DDL from the TPC tools (`dss.ddl`) for `nation, part, supplier, lineitem, partsupp, orders`; baseline indexes are the primary keys only, no foreign-key indexes.
- **Data:** `dbgen -s 0.1` loaded into `main`. Expected rows: `lineitem` ≈ 600k, `orders` ≈ 150k, `partsupp` ≈ 80k, `part` 20k, `supplier` 1k, `nation` 25 `[U]`. `alt`: same keys, redrawn measures (`setseed(0.77)`): `UPDATE lineitem SET l_quantity = 1 + floor(random()*50), l_discount = round((random()*0.10)::numeric, 2), l_extendedprice = round((900 + random()*100000)::numeric, 2); UPDATE partsupp SET ps_supplycost = round((1 + random()*999)::numeric, 2); UPDATE orders SET o_totalprice = round((1000 + random()*400000)::numeric, 2);` then `VACUUM (FREEZE, ANALYZE)`.
- **Query:**

```sql
SELECT nation, o_year, SUM(amount) AS sum_profit
FROM (SELECT n_name AS nation, EXTRACT(YEAR FROM o_orderdate) AS o_year,
             l_extendedprice * (1 - l_discount) - ps_supplycost * l_quantity AS amount
      FROM part, supplier, lineitem, partsupp, orders, nation
      WHERE s_suppkey = l_suppkey AND ps_suppkey = l_suppkey AND ps_partkey = l_partkey
        AND p_partkey = l_partkey AND o_orderkey = l_orderkey AND s_nationkey = n_nationkey
        AND p_name LIKE $1) AS profit
GROUP BY nation, o_year ORDER BY nation, o_year DESC;
```

- **Parameters:** `$1 text`; domain `text_template` `'%' || word || '%'` over the 92 TPC-H colour words (`choice`, 92 values).
- **Result:** `ordered`; columns `text, int, numeric(round 2)`; up to 175 rows; `min_result_rows = 100`.
- **Allowed functions:** `sum`, `extract`. **Room:** join order, early filter on `part`, CTE, trigram index on `p_name`, composite indexes on `lineitem`/`partsupp`.

### A.2 `tpch_q18_large_volume` (family `tpch`)

- **Schema and data:** as A.1 for `customer, orders, lineitem`; the perturbation of `alt` is the same.
- **Query** (derived from TPC-H Q18; two changes: a date parameter that enlarges the parameter domain, and a final `o_orderkey` sort key so that `LIMIT 100` has no ties):

```sql
SELECT c_name, c_custkey, o_orderkey, o_orderdate, o_totalprice, SUM(l_quantity) AS sum_qty
FROM customer, orders, lineitem
WHERE o_orderkey IN (SELECT l_orderkey FROM lineitem GROUP BY l_orderkey HAVING SUM(l_quantity) > $1)
  AND o_orderdate >= $2 AND c_custkey = o_custkey AND o_orderkey = l_orderkey
GROUP BY c_name, c_custkey, o_orderkey, o_orderdate, o_totalprice
ORDER BY o_totalprice DESC, o_orderdate, o_orderkey LIMIT 100;
```

- **Parameters:** `$1 numeric` `int_range` 150–170, `$2 date` `date_range` 1992-01-01 – 1994-12-31 (domain ≈ 23,016 values). The sum of one order can reach 200; the 150–170 range was chosen so the anchor returns at least 10 rows on the fixed data.
- **Result:** `ordered`; columns `text, int, int, date, numeric, numeric`; `min_result_rows = 10`.
- **Allowed functions:** `sum`. **Room:** semi-join or pre-aggregated `lineitem`, covering index such as `(l_orderkey) INCLUDE (l_quantity)`, index on `orders(o_orderdate)`.

### A.3 `job_17a_multi_join` (family `job`, synthetic JOB-like)

- **Schema** (baseline indexes: primary keys only):

```sql
CREATE TABLE title (id int PRIMARY KEY, title text NOT NULL, production_year int);
CREATE TABLE name (id int PRIMARY KEY, name text NOT NULL);
CREATE TABLE keyword (id int PRIMARY KEY, keyword text NOT NULL);
CREATE TABLE company_name (id int PRIMARY KEY, name text NOT NULL, country_code text);
CREATE TABLE cast_info (id int PRIMARY KEY, person_id int NOT NULL, movie_id int NOT NULL, role_id int NOT NULL);
CREATE TABLE movie_keyword (id int PRIMARY KEY, movie_id int NOT NULL, keyword_id int NOT NULL);
CREATE TABLE movie_companies (id int PRIMARY KEY, movie_id int NOT NULL, company_id int NOT NULL, company_type_id int NOT NULL);
```

- **Generator** (skew through `random()^k` concentrates mass on low ids):

```sql
INSERT INTO title SELECT g, 'title '||g, 1950 + (random()*70)::int FROM generate_series(1, 200000) g;
INSERT INTO name SELECT g, chr(65 + (random()*25)::int) || 'name' || g FROM generate_series(1, 300000) g;
INSERT INTO keyword SELECT g, CASE WHEN g = 1 THEN 'character-name-in-title' ELSE 'kw' || g END FROM generate_series(1, 20000) g;
INSERT INTO company_name SELECT g, 'company '||g, (ARRAY['[us]','[gb]','[fr]','[de]','[jp]'])[1 + (random()*4)::int] FROM generate_series(1, 20000) g;
INSERT INTO cast_info SELECT g, 1 + floor(300000*random()^2)::int, 1 + floor(200000*random())::int, 1 + (random()*10)::int FROM generate_series(1, 1500000) g;
INSERT INTO movie_keyword SELECT g, 1 + floor(200000*random())::int, 1 + floor(20000*random()^3)::int FROM generate_series(1, 600000) g;
INSERT INTO movie_companies SELECT g, 1 + floor(200000*random())::int, 1 + floor(20000*random()^2)::int, 1 + (random()*3)::int FROM generate_series(1, 400000) g;
```

- **Query** (the shape of JOB 17a, with the constants as parameters):

```sql
SELECT MIN(n.name) AS member_name, MIN(t.title) AS movie_title
FROM cast_info AS ci, company_name AS cn, keyword AS k, movie_companies AS mc,
     movie_keyword AS mk, name AS n, title AS t
WHERE cn.country_code = $1 AND k.keyword = $2 AND n.name LIKE $3
  AND n.id = ci.person_id AND ci.movie_id = t.id AND t.id = mk.movie_id AND mk.keyword_id = k.id
  AND t.id = mc.movie_id AND mc.company_id = cn.id AND ci.movie_id = mc.movie_id
  AND ci.movie_id = mk.movie_id AND mc.movie_id = mk.movie_id;
```

- **Parameters:** `$1 text` choice of 5 country codes; `$2 text` choice of `character-name-in-title` and `kw2 … kw200`; `$3 text` choice `'A%' … 'Z%'` (domain 26,130 combinations).
- **Result:** `any`; one row, columns `text, text`; `min_result_rows = 1` with both cells non-NULL (a draw returning NULL is refused and the next draw is taken, §10.4). **Allowed functions:** `min`. **Room:** join restructuring, CTE materialisation, partial or composite indexes on `movie_keyword`, `cast_info`.

### A.4 `oss_supabase_audit_filter` (family `audit`)

- **Schema** (baseline: primary key only):

```sql
CREATE TABLE audit_log_entries (id uuid PRIMARY KEY, instance_id uuid, payload jsonb NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now(), ip_address varchar(64) NOT NULL DEFAULT '');
```

- **Generator** (1.5M rows): `INSERT INTO audit_log_entries SELECT md5(g::text)::uuid, '00000000-0000-0000-0000-000000000001', jsonb_build_object('action', (ARRAY['login','login','login','logout','logout','token_refresh','token_refresh','user_signedup','user_deleted'])[1 + (random()*8)::int], 'actor_id', 'u' || (1 + floor(5000*random()^2)::int)), timestamptz '2026-01-01' + random() * interval '365 days', '10.0.' || (random()*255)::int || '.' || (random()*255)::int FROM generate_series(1, 1500000) g;`
- **Query** (the date casts are the non-SARGable part; the sandbox time zone is UTC, so the range form is equivalent):

```sql
SELECT (SELECT count(*) FROM audit_log_entries WHERE created_at::date >= $1 AND created_at::date < $2 AND payload->>'action' = 'login') AS logins,
       (SELECT count(*) FROM audit_log_entries WHERE created_at::date >= $1 AND created_at::date < $2 AND payload->>'action' = 'logout') AS logouts,
       (SELECT count(DISTINCT payload->>'actor_id') FROM audit_log_entries WHERE created_at::date >= $1 AND created_at::date < $2) AS actors;
```

- **Parameters:** `$1+$2` `date_window` with `start 2026-01-01 … 2026-11-30`, `span 7 … 60` days (domain ≈ 18,000).
- **Result:** `any`; one row, columns `int, int, int`; `min_result_rows = 1` with `logins > 0`. **Allowed functions:** `count`. **Room:** `created_at >= $1 AND created_at < $2`, one scan with `count(*) FILTER (WHERE …)`, B-tree on `created_at`, GIN `jsonb_path_ops`, partial index on `action`.

### A.5 `oss_django_orm_pagination` (family `django`)

- **Schema** (baseline indexes as an ORM creates for foreign keys):

```sql
CREATE TABLE app_txn (id bigserial PRIMARY KEY, tenant_id int NOT NULL, customer_id int NOT NULL,
  created_at timestamptz NOT NULL, amount numeric(12,2) NOT NULL);
CREATE INDEX app_txn_tenant_id_idx ON app_txn (tenant_id);
CREATE INDEX app_txn_customer_id_idx ON app_txn (customer_id);
```

- **Generator** (1.5M rows): `INSERT INTO app_txn (tenant_id, customer_id, created_at, amount) SELECT 1 + floor(200*random()^3)::int, 1 + floor(20000*random())::int, timestamptz '2025-01-01' + random() * interval '730 days', round((random()*1000)::numeric, 2) FROM generate_series(1, 1500000);` (tenant 1 holds about 17 % of the rows).
- **Query:**

```sql
SELECT t.id, t.created_at, t.amount,
       (SELECT count(*) FROM app_txn t2 WHERE t2.tenant_id = t.tenant_id AND t2.customer_id = t.customer_id AND t2.created_at <= t.created_at) AS customer_seq
FROM app_txn t WHERE t.tenant_id = $1
ORDER BY t.created_at DESC, t.id DESC OFFSET $2 LIMIT 50;
```

- **Parameters:** `$1 int4` choice of the tenants that have at least 20,050 rows (list stored in `lock.json`); `$2 int8` `int_range` 0–1,000 in steps of 50 (the 1,000 ceiling keeps the baseline within the 2,000 ms rule; measured in issue #109).
- **Result:** `ordered` (the `id` tie-break makes the order total); 50 rows; columns `int, timestamp (UTC), numeric, int`; `min_result_rows = 50`. **Allowed functions:** `count`. **Room:** pre-aggregated CTE joined to the page, composite index `(tenant_id, created_at, id)`; a keyset rewrite is not possible under the fixed parameter signature.

---

## Appendix B. Phase 2 profiler findings (not used by the MVP)

Executed on Python 3.12.10 `[V]` (`tooling/prototypes/profiler/profiler_2pass.py`):

- **Pass 1 (memory):** `tracemalloc.start(5)`, `reset_peak()`, run, `get_traced_memory()`, `take_snapshot()`. The peak was identical over 3 runs (808,944 bytes).
- **Pass 2 (calls and lines):** `sys.monitoring.use_tool_id(PROFILER_ID)`, `register_callback`, `set_events(PY_START | PY_RETURN | CALL | LINE)`; callbacks return `sys.monitoring.DISABLE` for code outside the target. Teardown in `finally`: `set_events(tool, 0)` then `free_tool_id`; reusing an id without freeing raises `ValueError: tool 2 is already in use`. Event counts were identical over 3 runs (LINE 60004, CALL 20001), so they can serve as a deterministic metric, unlike wall time.
- **Correction to the source document (C-22):** `tracemalloc` and `sys.monitoring` can run together with the same event counts. The valid reason for two passes is contamination: callbacks allocate memory (peak +1.5 KB) and per-event timing is meaningless under `tracemalloc`. Overhead on micro workloads was ×30–48; re-measure on real workloads.
- **Phase 2 scoring sketch `[A]`:** peak traced bytes and `CALL + LINE` counts as deterministic metrics, with the same `G`, `D`, and EMA machinery; gate: `ruff` clean under the §9.3 configuration, `radon` CC ≤ 10, identical outputs on hidden inputs, `--network=none` sandbox.

---

## Appendix C. Glossary and notation

**Bittensor terms**

| Term | Meaning |
| --- | --- |
| netuid | numeric id of a subnet |
| hotkey / coldkey | the hotkey signs operational messages (requests, weights); the coldkey holds funds and stake and owns hotkeys |
| UID | slot number of a registered hotkey in a subnet; freed and reused when a hotkey is deregistered |
| metagraph | snapshot of a subnet's neurons: hotkey, coldkey, stake, validator permit, served endpoint |
| tempo | number of blocks per emission epoch; default 360 (≈72 min at 12 s per block) |
| emission, alpha | per-tempo reward in the subnet's own token (alpha); the alpha price is TAO per alpha in the subnet's pool |
| Yuma Consensus | algorithm that turns validators' weights into incentive for miners and dividends for validators |
| vtrust | how closely a validator's weights agree with consensus |
| validator permit | right of the top-stake validators (up to `max_allowed_validators`) to set weights |
| immunity period | number of blocks in which a new UID cannot be pruned |
| commit-reveal | weights are encrypted when submitted and revealed by the chain after `commit_reveal_period` tempos |
| `set-children` | a parent hotkey lends stake weight to a child hotkey on one subnet |
| gamma | credit minted by burning alpha for subnet services `[R]` |
| SN4, SN53, SN60, SN62 | subnet numbers: Targon, Engy, Bitsec, Ridges `[R]` |
| `finney`, `test`, `local` | mainnet, testnet, local chain |

**Project terms:** *sidecar* = the Python process that calls the Bittensor SDK for the Rust binaries (§5.6). *Portal* = the web site under `web/`. *Monorepo* = this repository with `crates/`, `sidecar/`, `docs/`, `web/`, `benchmarks/`. *Release train* = the dated list of versions and their gates (§12.7). *`SCORING_VERSION`* = the integer that identifies the scoring contract and equals the chain's `weights_version`. *round* = `ROUND_BLOCKS` blocks in which one task is run (`round_id = block // 120`). There is no separate "epoch" in this specification. *Anchor* = the generated baseline query and schema of the round, the baseline of every score; the *champion* was removed (§7.7). *Candidate* = a miner's solution under evaluation. *Cluster* = connected component of equivalent entries (§7.5). *Dataset instance* = database `main` or `alt` in the sandbox image.

**Score notation (§7):** `R`, `C` = Buffer I/O and planner cost of a candidate, `R0`, `C0` = the anchor's; `L`, `L0` = canonical AST node counts; `I` = raw score; `G` = gate (0 or 1); `X` = index-size factor; `P` = bloat factor; `D` = dedup factor; `E = I·D`; `K` = number of kept miners in the top fraction of one ranking; `W` = EMA weight. These symbols are unrelated to the evidence tags `[R]`, `[D]` and to the ID prefixes `R-nn`, `C-nn`, `D1…`, `CM-nn`.

## Appendix D. Review disposition (2026-12-12)

The review of spec v3 ran on 2026-12-12 (five reports, local `egm-review/v3/`). This appendix records what was applied to this document and what was not, so that the specification is final for implementation.

**Applied in this revision.**

| Finding | Change |
| --- | --- |
| Guard rules 3 and 5 rejected CTE references and a subquery-only `FROM` (blocker) | §6.3 rules 3 and 5 resolve CTE names and count task tables transitively |
| Parameter sampling was unspecified and consensus-critical (blocker) | §8.3 pins the generator, the seed expansion, the draw order, and the reference vectors; §6.10 adds the `tera-tasks` signatures |
| Core contracts were missing (blocker) | §6.10 adds `tera-tasks`, `derive_result_seed`, the round runner, the store, and the EMA state (the champion and verify-set parts were removed by D29) |
| Image digest, `lock.json` and the release were circular (blocker) | §8.8 fixes the family map and the build, measure, lock, release order; V-12 only re-tags |
| S5-a demanded 44 reject cases; the corpus has 39 (blocker) | S5-a reads the count from the file |
| S6-i demanded 1e-12; the fixture declares 1e-6 (blocker) | S6-i uses the `tolerance` of the fixture |
| S5-c assumed every reject payload fails with a permission error (blocker) | S5-c asserts containment by `class`; CM-06 adds the field before the freeze |
| The Must tier did not fit the calendar (blocker) | §1.2 adds the Must-minus tier, the longer de-scope order, and the 12-24 guard fallback |
| V-7 covered scoring only (blocker) | V-7 lists every consensus path |
| A Python remnant in the alternatives table | §1.4 row now names the Rust evaluator |

**Not applied.**

The review also reported Major and Nit findings about design choices the owner confirmed: per-tier EMA and tiering (D13), the champion mechanism (D11), the Rust and Python split (D16), and the release train (D18). They stay as the recorded risks R-17 and R-18 and are decided at the v1.0 gate (CM-24). None of them changes a test, a number, or a contract in this revision. The tiering (D13) and champion (D11) choices were later superseded by D29 (issue #135). The reports stay in `egm-review/v3/` (untracked) as the audit trail.
