# Execution

One issue per commit of the plan in `Dokumentasi.md` section 12.5, plus targeted CI fixes and the owner actions that need a person, a wallet, or money. The issue body carries the exact write scope and the acceptance command. This file is the live execution map after `v0.2.0` (`108f82b`): what is already merged, which issues can run in parallel right now, and which shared files must be serialized at merge time.

## How to work in parallel

1. Pick an issue labeled `status:ready` from the active wave below.
2. Create one isolated `git worktree` per issue: `git worktree add ../wt-<issue> -b <type>/<issue>-<slug> origin/main`. Never mix two issues in one branch or pull request.
3. Read the sections of `Dokumentasi.md` named in the issue. `Dokumentasi.md` is the normative contract; this file is the operational map.
4. Write the tests first, then the smallest change that makes the issue's acceptance command pass.
5. Open one pull request per issue, squash-merged, with a Conventional Commit title and `Closes #n` in the body (never put `(#n)` in the title).
6. Paste the acceptance command output in the pull request. A green full suite is not evidence for a single criterion.

## Shared-file serialization rules

Lanes run in parallel (`lane:core`, `lane:sql`, `lane:sandbox`, `lane:chain`, `lane:ops`, `lane:web`, `lane:evidence`), subject to four merge-time locks:

1. **Protected spec tests (`crates/tera-spec-tests/**`, `tests/pending.toml`, `tests/protected.manifest`)**: Multiple worktrees can implement code and replace their assigned `todo!()` test bodies in parallel. Right before squash-merge, rebase the branch onto `origin/main` and have the owner run `PGFIN_HUMAN_UPDATE=1 cargo xtask protect-tests --update --base origin/main` once on an interactive TTY (with `Protected-Change: <reason>` trailer or `tests-change-approved` label). Issues `#18` and `#26` touch zero protected files and merge with zero manifest lock.
2. **`crates/tera-sql/src/lib.rs` (`#18` and `#17`)**: Run `#18` (`gate.rs`) in Wave A and `#17` (`anonymize.rs`) in Wave B so they do not collide on `lib.rs` (`#16` depends on `#18`; nothing depends on `#17`).
3. **`crates/tera-cli/**` (`#14`, `#17`, `#23`)**: Keep `tera-cli` out of `#14` (implement `lock_task` as a `tera-tasks` library API in `#14`), wire the `tera-finops` CLI binary in `#17` (Wave B), and add `empirical` in `#23` (Wave F).
4. **`crates/tera-validator/**` (`#16` -> `#20` -> `#21`)**: Run sequentially along the validator spine (`evaluator.rs` -> `round.rs` and `miner_client.rs` -> `weights.rs`).

## Active waves (post-`v0.2.0`)

Fourteen commits (`CM-01`, `CM-03`, `CM-04`, `CM-05` code, `CM-06` to `CM-13`, `CM-25`, `CM-27`, and owner action `O-03` `#30`) are already merged on `main`. Issue `#70` is already resolved by PR `#69` (`pipeline.yml` line 286).

| Wave | Waits for | Coding issues in wave | Concurrent owner actions | Max parallel coding worktrees |
| --- | --- | --- | --- | --- |
| **Pre-Wave** | `v0.2.0` (`main`) | [#78](https://github.com/maziazi-labs/tera-subnet/issues/78) (`cargo-workspace` + `web/package.json`), [#2](https://github.com/maziazi-labs/tera-subnet/issues/2) (`protect.rs` fixes + `--record-scaffold`) | [#28](https://github.com/maziazi-labs/tera-subnet/issues/28) O-01, [#29](https://github.com/maziazi-labs/tera-subnet/issues/29) O-02, [#33](https://github.com/maziazi-labs/tera-subnet/issues/33) O-06, [#35](https://github.com/maziazi-labs/tera-subnet/issues/35) O-08 | **1** (or 2 if `#2` and `#78` are combined) |
| **Wave A** | Pre-Wave | [#14](https://github.com/maziazi-labs/tera-subnet/issues/14) CM-14 (`tera-tasks`), [#18](https://github.com/maziazi-labs/tera-subnet/issues/18) CM-18 (`tera-sql` gate), [#19](https://github.com/maziazi-labs/tera-subnet/issues/19) CM-19 (`tera-miner` cache & strategies), [#26](https://github.com/maziazi-labs/tera-subnet/issues/26) CM-26 (`web` `/benchmarks` on fixtures) | [#5](https://github.com/maziazi-labs/tera-subnet/issues/5) live skeleton run (after `#28`), [#31](https://github.com/maziazi-labs/tera-subnet/issues/31) O-04 | **4** (`#14`, `#18`, `#19`, `#26`; `#18` and `#26` have zero overlap with any other PR) |
| **Wave B** | CM-14, CM-18 | [#15](https://github.com/maziazi-labs/tera-subnet/issues/15) CM-15 (`tera-sandbox` + PG16 Docker + `render.rs`/`index.rs` fixes), [#17](https://github.com/maziazi-labs/tera-subnet/issues/17) CM-17 (`tera-sql` anonymizer + `tera-cli`) | [#32](https://github.com/maziazi-labs/tera-subnet/issues/32) O-05 (provision 3 miner VMs + validator host) | **2** (`#15` and `#17`; separate crates and test files) |
| **Wave C** | CM-15, CM-18 | [#16](https://github.com/maziazi-labs/tera-subnet/issues/16) CM-16 (`tera-validator` evaluator & equivalence) | `#32` host soak prep | **1** (critical spine) |
| **Wave D** | CM-16, CM-19 | [#20](https://github.com/maziazi-labs/tera-subnet/issues/20) CM-20 (`tera-validator` full round runner, store, SSRF, sidecar concurrency/reconnect) | `#32` host readiness | **1** (or **2** if `#22` Dockerfile & runbook prep starts in parallel) |
| **Wave E** | CM-20 | [#21](https://github.com/maziazi-labs/tera-subnet/issues/21) CM-21 (`tera-validator` weight setter hardening, 3 remaining T-10 spec tests, `v0.3.0` gate) | Live testnet dry run | **1** |
| **Wave F** | CM-15, CM-21 | [#22](https://github.com/maziazi-labs/tera-subnet/issues/22) CM-22 (release tarballs, wheel, GHCR images, runbook, `v0.4.0`) | `#32` 10-round soak on Bittensor testnet (`test`) | **1** |
| **Wave G** | CM-16, CM-22 | [#23](https://github.com/maziazi-labs/tera-subnet/issues/23) CM-23 (three-arm heterogeneous empirical harness & `results.json`) | [#34](https://github.com/maziazi-labs/tera-subnet/issues/34) O-07 prep | **1** |
| **Wave H** | CM-22, CM-23, CM-26 | [#24](https://github.com/maziazi-labs/tera-subnet/issues/24) CM-24 (unified Starlight `docs/`, whitepaper, README, `v1.0.0-rc.1` then `v1.0.0`) | [#34](https://github.com/maziazi-labs/tera-subnet/issues/34) O-07 (pitch deck & demo video) | **1** (+ `#26` live-data binding if deferred) |
| **Wave I** | CM-24, O-07 | None | [#36](https://github.com/maziazi-labs/tera-subnet/issues/36) O-09 (HackQuest submission by 2027-01-12 22:59 WIB) | **0** (owner submission) |

## Commits

| Issue | Commit | Title | Lane | Priority | Status | Blocked by |
| --- | --- | --- | --- | --- | --- | --- |
| [#1](https://github.com/maziazi-labs/tera-subnet/issues/1) | CM-01 | `chore: init workspace, licence, ignore rules, prototypes, fixtures` | `lane:ops` | `priority:must` | done (PR #37) | nothing |
| [#2](https://github.com/maziazi-labs/tera-subnet/issues/2) | CM-02 | `ci: protected-test manifest, release dry run, action pinning` | `lane:ops` | `priority:must` | ready (remainder: `protect.rs` `spec_test!` scan, `--record-scaffold`, `scoring-version-check`) | nothing |
| [#78](https://github.com/maziazi-labs/tera-subnet/issues/78) | CI-01 | `ci(release): let the cargo-workspace plugin keep Cargo.lock in step with the release` | `lane:ops` | `priority:must` | ready (also add `web/package.json`) | nothing |
| [#70](https://github.com/maziazi-labs/tera-subnet/issues/70) | CM-39 | `ci: release-please reads release-please-config.json` | `lane:ops` | `priority:must` | done (PR #69; ready to close) | nothing |
| [#3](https://github.com/maziazi-labs/tera-subnet/issues/3) | CM-03 | `feat(core): wire types, error codes, constants, schemas, stub crates` | `lane:core` | `priority:must` | done (PR #40) | CM-01 |
| [#4](https://github.com/maziazi-labs/tera-subnet/issues/4) | CM-04 | `feat(sidecar): five-command sidecar, Rust client, FakeSidecar` | `lane:chain` | `priority:must` | done (PR #41, #65) | CM-03 |
| [#5](https://github.com/maziazi-labs/tera-subnet/issues/5) | CM-05 | `feat(skeleton): echo miner, minimal validator round, weights on testnet` | `lane:chain` | `priority:must` | code merged (PR #45); live gate blocked by O-01 (`#28`) | O-01 (`#28`) |
| [#6](https://github.com/maziazi-labs/tera-subnet/issues/6) | CM-06 | `test(adversarial): six scenarios, fakes, corpus classes (pending)` | `lane:core` | `priority:must` | done (PR #44) | CM-03 |
| [#7](https://github.com/maziazi-labs/tera-subnet/issues/7) | CM-07 | `test(scoring): formula, dedup, tiering, champion (pending)` | `lane:core` | `priority:must` | done (PR #42) | CM-03 |
| [#8](https://github.com/maziazi-labs/tera-subnet/issues/8) | CM-08 | `test: corpus, hash, anonymizer, legacy guard (pending); record scaffold commit` | `lane:core` | `priority:must` | done (PR #46; `--record-scaffold` finished in `#2`) | CM-06, CM-07 |
| [#9](https://github.com/maziazi-labs/tera-subnet/issues/9) | CM-09 | `feat(scoring): gate, penalties, raw score` | `lane:core` | `priority:must` | done (PR #49) | CM-06, CM-07, CM-08 |
| [#10](https://github.com/maziazi-labs/tera-subnet/issues/10) | CM-10 | `feat(scoring): dedup with champion copies and clusters` | `lane:core` | `priority:must` | done (PR #57, #64; 3 `scoring_formula` bodies finished in `#21`) | CM-09 |
| [#11](https://github.com/maziazi-labs/tera-subnet/issues/11) | CM-11 | `feat(scoring): tiering, hotkey-keyed EMA, weight vector, champion update` | `lane:core` | `priority:must` | done (PR #79; `v0.2.0`) | CM-09, CM-10 |
| [#12](https://github.com/maziazi-labs/tera-subnet/issues/12) | CM-12 | `feat(sql): pg_query guard, index rules, renderer` | `lane:sql` | `priority:must` | done (PR #50, #73) | CM-06, CM-08 |
| [#13](https://github.com/maziazi-labs/tera-subnet/issues/13) | CM-13 | `feat(sql): canonical hash and plan-shape hash` | `lane:sql` | `priority:must` | done (PR #68) | CM-12 |
| [#14](https://github.com/maziazi-labs/tera-subnet/issues/14) | CM-14 | `feat(tasks): specs, parameter sampling, lock generator` | `lane:core` | `priority:must` | **ready** | nothing (CM-08, CM-12 merged) |
| [#15](https://github.com/maziazi-labs/tera-subnet/issues/15) | CM-15 | `feat(sandbox): image recipe, container runner, executors, measurement` | `lane:sandbox` | `priority:must` | blocked | CM-14 (`#14`) |
| [#16](https://github.com/maziazi-labs/tera-subnet/issues/16) | CM-16 | `feat(validator): evaluator pipeline and equivalence` | `lane:sandbox` | `priority:must` | blocked | CM-15 (`#15`), CM-18 (`#18`) |
| [#17](https://github.com/maziazi-labs/tera-subnet/issues/17) | CM-17 | `feat(sql): anonymizer and tera-finops CLI` | `lane:sql` | `priority:should` | **ready** (run in Wave B after `#18` to avoid `tera-sql/src/lib.rs` merge conflict) | nothing (CM-12 merged) |
| [#18](https://github.com/maziazi-labs/tera-subnet/issues/18) | CM-18 | `feat(sql): maintainability gate` | `lane:sql` | `priority:should` | **ready** (zero protected-file locks) | nothing (CM-12 merged) |
| [#19](https://github.com/maziazi-labs/tera-subnet/issues/19) | CM-19 | `feat(miner): axum service, answer cache, strategies` | `lane:chain` | `priority:must` | **ready** | nothing (CM-05 code merged) |
| [#20](https://github.com/maziazi-labs/tera-subnet/issues/20) | CM-20 | `feat(validator): miner client with SSRF limits, round runner` | `lane:chain` | `priority:must` | blocked | CM-16 (`#16`), CM-19 (`#19`) |
| [#21](https://github.com/maziazi-labs/tera-subnet/issues/21) | CM-21 | `feat(validator): weight setter hardening` | `lane:chain` | `priority:must` | blocked | CM-20 (`#20`) |
| [#22](https://github.com/maziazi-labs/tera-subnet/issues/22) | CM-22 | `ci: release assets, GHCR images, sandbox-images workflow, runbook` | `lane:ops` | `priority:must` | blocked | CM-15 (`#15`), CM-21 (`#21`) |
| [#23](https://github.com/maziazi-labs/tera-subnet/issues/23) | CM-23 | `feat(empirical): three-arm harness and results.json` | `lane:evidence` | `priority:must` | blocked | CM-16 (`#16`), CM-22 (`#22`) |
| [#24](https://github.com/maziazi-labs/tera-subnet/issues/24) | CM-24 | `docs: reference pages, whitepaper source, README; 1.0.0 gate` | `lane:web` | `priority:must` | blocked | CM-22 (`#22`), CM-23 (`#23`) |
| [#25](https://github.com/maziazi-labs/tera-subnet/issues/25) | CM-25 | `feat(web): Astro scaffold, tokens, routes with fixtures` | `lane:web` | `priority:must` | done (PR #39) | CM-01 |
| [#26](https://github.com/maziazi-labs/tera-subnet/issues/26) | CM-26 | `feat(web): benchmarks page, SQL diff panel, estimator` | `lane:web` | `priority:must` | **ready** (UI & tests against `fixtures.ts` now; live data binds after `#23`) | nothing (CM-25 merged) |
| [#27](https://github.com/maziazi-labs/tera-subnet/issues/27) | CM-27 | `feat(web): network page with live and snapshot modes` | `lane:web` | `priority:must` | done (PR #43) | CM-25 |

## Owner actions

These need a person, a wallet, or money. They are labeled `type:owner-action` and are never closed by an agent.

| Issue | Action | Lane | Priority | Status | Blocked by |
| --- | --- | --- | --- | --- | --- |
| [#28](https://github.com/maziazi-labs/tera-subnet/issues/28) | `chore(owner): wallets, subnet registration on test, start-call, hyperparameters` | `lane:ops` | `priority:must` | **ready (urgent before 2026-12-23)** | nothing |
| [#29](https://github.com/maziazi-labs/tera-subnet/issues/29) | `chore(owner): secrets and the release-please org setting` | `lane:ops` | `priority:must` | **ready** | nothing |
| [#30](https://github.com/maziazi-labs/tera-subnet/issues/30) | `chore(owner): rulesets on main and v* tags` | `lane:ops` | `priority:must` | done (closed) | CM-01 |
| [#31](https://github.com/maziazi-labs/tera-subnet/issues/31) | `chore(owner): repository About, topics, homepage` | `lane:ops` | `priority:should` | **ready** | nothing (portal URL after `#29` deploy) |
| [#32](https://github.com/maziazi-labs/tera-subnet/issues/32) | `chore(owner): three free x86_64 miner hosts and validator host` | `lane:ops` | `priority:must` | **ready** (host provisioning unblocked; full soak after `#28` & `#21`) | `#28` (for chain registration) |
| [#33](https://github.com/maziazi-labs/tera-subnet/issues/33) | `chore(owner): five interviews with DBAs or database engineers` | `lane:evidence` | `priority:should` | **ready** | nothing |
| [#34](https://github.com/maziazi-labs/tera-subnet/issues/34) | `chore(owner): pitch deck draft and demo video` | `lane:evidence` | `priority:should` | blocked | CM-23 (`#23`), O-06 (`#33`) |
| [#35](https://github.com/maziazi-labs/tera-subnet/issues/35) | `chore(owner): confirm the open decisions D6, D8, D23` | `lane:ops` | `priority:should` | **ready** | nothing |
| [#36](https://github.com/maziazi-labs/tera-subnet/issues/36) | `chore(owner): HackQuest submission by 2027-01-12 22:59 WIB` | `lane:ops` | `priority:must` | blocked | CM-24 (`#24`), O-07 (`#34`) |

## Order of the releases

`release-gates.toml` holds the train: `0.1.0` (tagged 2026-12-13, live skeleton check tracked in `#5`), `0.2.0` (tagged 2026-12-13, remaining 3 `T-10` spec tests cleared by `#21`), `0.3.0` after CM-21, `0.4.0` after CM-22 and `#32` soak, `1.0.0-rc.1` and `1.0.0` after CM-24. A release pull request is merged only when `cargo xtask release-check <version>` passes the gate of its row.
