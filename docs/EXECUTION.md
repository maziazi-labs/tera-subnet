# Execution

One issue per commit of the plan in `Dokumentasi.md` section 12.5, plus the owner actions that need a person, a wallet, or money. The issue body carries the write scope and the acceptance command. This file is the map: what can start now, which lane it belongs to, and what it waits for.

## How to work

1. Pick an issue labeled `status:ready`, or the next one in your lane.
2. Read the sections named in the issue. `Dokumentasi.md` is the contract; this file is not.
3. Write the tests first, then the smallest change that makes the acceptance command pass.
4. Open one pull request per issue, squash-merged, titled as the commit in the table below. Never put an issue number in the title; write `Closes #n` in the body.
5. Paste the acceptance output in the pull request. A green full suite is not evidence for one criterion.

Lanes run in parallel: `lane:core`, `lane:sql`, `lane:sandbox`, `lane:chain`, `lane:ops`, `lane:web`, `lane:evidence`. Two issues in the same lane that touch the same files are done one after the other. The rules are in `CONTRIBUTING.md`.

## Waves

A wave starts when every issue it waits for is merged. Inside a wave the issues are independent.

| Wave | Waits for | Issues |
| --- | --- | --- |
| 0 | nothing | [#1](https://github.com/maziazi-labs/tera-subnet/issues/1) CM-01 |
| 1 | CM-01 | [#2](https://github.com/maziazi-labs/tera-subnet/issues/2) CM-02, [#3](https://github.com/maziazi-labs/tera-subnet/issues/3) CM-03, [#25](https://github.com/maziazi-labs/tera-subnet/issues/25) CM-25, [#28](https://github.com/maziazi-labs/tera-subnet/issues/28) O-01, [#29](https://github.com/maziazi-labs/tera-subnet/issues/29) O-02, [#31](https://github.com/maziazi-labs/tera-subnet/issues/31) O-04, [#33](https://github.com/maziazi-labs/tera-subnet/issues/33) O-06, [#35](https://github.com/maziazi-labs/tera-subnet/issues/35) O-08 |
| 2 | CM-03 | [#4](https://github.com/maziazi-labs/tera-subnet/issues/4) CM-04, [#6](https://github.com/maziazi-labs/tera-subnet/issues/6) CM-06, [#7](https://github.com/maziazi-labs/tera-subnet/issues/7) CM-07 |
| 3 | CM-04, CM-06, CM-07, O-01 | [#5](https://github.com/maziazi-labs/tera-subnet/issues/5) CM-05, [#8](https://github.com/maziazi-labs/tera-subnet/issues/8) CM-08 |
| 4 | CM-06, CM-07, CM-08 | [#9](https://github.com/maziazi-labs/tera-subnet/issues/9) CM-09, [#12](https://github.com/maziazi-labs/tera-subnet/issues/12) CM-12, [#17](https://github.com/maziazi-labs/tera-subnet/issues/17) CM-17, [#18](https://github.com/maziazi-labs/tera-subnet/issues/18) CM-18 |
| 5 | CM-05, CM-08, CM-09, CM-12 | [#10](https://github.com/maziazi-labs/tera-subnet/issues/10) CM-10, [#13](https://github.com/maziazi-labs/tera-subnet/issues/13) CM-13, [#14](https://github.com/maziazi-labs/tera-subnet/issues/14) CM-14, [#19](https://github.com/maziazi-labs/tera-subnet/issues/19) CM-19 |
| 6 | CM-05, CM-09, CM-10, CM-12, CM-14 | [#11](https://github.com/maziazi-labs/tera-subnet/issues/11) CM-11, [#15](https://github.com/maziazi-labs/tera-subnet/issues/15) CM-15, [#16](https://github.com/maziazi-labs/tera-subnet/issues/16) CM-16, [#20](https://github.com/maziazi-labs/tera-subnet/issues/20) CM-20 |
| 7 | CM-01, CM-05, CM-11, CM-15, CM-16, CM-20, CM-25 | [#21](https://github.com/maziazi-labs/tera-subnet/issues/21) CM-21, [#22](https://github.com/maziazi-labs/tera-subnet/issues/22) CM-22, [#23](https://github.com/maziazi-labs/tera-subnet/issues/23) CM-23, [#27](https://github.com/maziazi-labs/tera-subnet/issues/27) CM-27, [#30](https://github.com/maziazi-labs/tera-subnet/issues/30) O-03, [#32](https://github.com/maziazi-labs/tera-subnet/issues/32) O-05 |
| 8 | CM-22, CM-23, CM-25 | [#24](https://github.com/maziazi-labs/tera-subnet/issues/24) CM-24, [#26](https://github.com/maziazi-labs/tera-subnet/issues/26) CM-26, [#34](https://github.com/maziazi-labs/tera-subnet/issues/34) O-07 |
| 9 | CM-24, O-07 | [#36](https://github.com/maziazi-labs/tera-subnet/issues/36) O-09 |

## Commits

| Issue | Commit | Title | Lane | Priority | Status | Blocked by |
| --- | --- | --- | --- | --- | --- | --- |
| [#1](https://github.com/maziazi-labs/tera-subnet/issues/1) | CM-01 | `chore: init workspace, licence, ignore rules, prototypes, fixtures` | `lane:ops` | `priority:must` | ready | nothing |
| [#2](https://github.com/maziazi-labs/tera-subnet/issues/2) | CM-02 | `ci: protected-test manifest, release dry run, action pinning` | `lane:ops` | `priority:must` | ready | CM-01 |
| [#3](https://github.com/maziazi-labs/tera-subnet/issues/3) | CM-03 | `feat(core): wire types, error codes, constants, schemas, stub crates` | `lane:core` | `priority:must` | ready | CM-01 |
| [#4](https://github.com/maziazi-labs/tera-subnet/issues/4) | CM-04 | `feat(sidecar): five-command sidecar, Rust client, FakeSidecar` | `lane:chain` | `priority:must` | blocked | CM-03 |
| [#5](https://github.com/maziazi-labs/tera-subnet/issues/5) | CM-05 | `feat(skeleton): echo miner, minimal validator round, weights on testnet` | `lane:chain` | `priority:must` | blocked | CM-04, O-01 |
| [#6](https://github.com/maziazi-labs/tera-subnet/issues/6) | CM-06 | `test(adversarial): six scenarios, fakes, corpus classes (pending)` | `lane:core` | `priority:must` | blocked | CM-03 |
| [#7](https://github.com/maziazi-labs/tera-subnet/issues/7) | CM-07 | `test(scoring): formula, dedup, tiering, champion (pending)` | `lane:core` | `priority:must` | blocked | CM-03 |
| [#8](https://github.com/maziazi-labs/tera-subnet/issues/8) | CM-08 | `test: corpus, hash, anonymizer, legacy guard (pending); record scaffold commit` | `lane:core` | `priority:must` | blocked | CM-06, CM-07 |
| [#9](https://github.com/maziazi-labs/tera-subnet/issues/9) | CM-09 | `feat(scoring): gate, penalties, raw score` | `lane:core` | `priority:must` | blocked | CM-06, CM-07, CM-08 |
| [#10](https://github.com/maziazi-labs/tera-subnet/issues/10) | CM-10 | `feat(scoring): dedup with champion copies and clusters` | `lane:core` | `priority:must` | blocked | CM-09 |
| [#11](https://github.com/maziazi-labs/tera-subnet/issues/11) | CM-11 | `feat(scoring): tiering, hotkey-keyed EMA, weight vector, champion update` | `lane:core` | `priority:must` | blocked | CM-09, CM-10 |
| [#12](https://github.com/maziazi-labs/tera-subnet/issues/12) | CM-12 | `feat(sql): pg_query guard, index rules, renderer` | `lane:sql` | `priority:must` | blocked | CM-06, CM-08 |
| [#13](https://github.com/maziazi-labs/tera-subnet/issues/13) | CM-13 | `feat(sql): canonical hash and plan-shape hash` | `lane:sql` | `priority:must` | blocked | CM-12 |
| [#14](https://github.com/maziazi-labs/tera-subnet/issues/14) | CM-14 | `feat(tasks): specs, parameter sampling, lock generator` | `lane:core` | `priority:must` | blocked | CM-08, CM-12 |
| [#15](https://github.com/maziazi-labs/tera-subnet/issues/15) | CM-15 | `feat(sandbox): image recipe, container runner, executors, measurement` | `lane:sandbox` | `priority:must` | blocked | CM-12, CM-14 |
| [#16](https://github.com/maziazi-labs/tera-subnet/issues/16) | CM-16 | `feat(validator): evaluator pipeline and equivalence` | `lane:sandbox` | `priority:must` | blocked | CM-15 |
| [#17](https://github.com/maziazi-labs/tera-subnet/issues/17) | CM-17 | `feat(sql): anonymizer and tera-finops CLI` | `lane:sql` | `priority:should` | blocked | CM-12 |
| [#18](https://github.com/maziazi-labs/tera-subnet/issues/18) | CM-18 | `feat(sql): maintainability gate` | `lane:sql` | `priority:should` | blocked | CM-12 |
| [#19](https://github.com/maziazi-labs/tera-subnet/issues/19) | CM-19 | `feat(miner): axum service, answer cache, strategies` | `lane:chain` | `priority:must` | blocked | CM-05 |
| [#20](https://github.com/maziazi-labs/tera-subnet/issues/20) | CM-20 | `feat(validator): miner client with SSRF limits, round runner` | `lane:chain` | `priority:must` | blocked | CM-05, CM-16 |
| [#21](https://github.com/maziazi-labs/tera-subnet/issues/21) | CM-21 | `feat(validator): weight setter hardening` | `lane:chain` | `priority:must` | blocked | CM-11, CM-20 |
| [#22](https://github.com/maziazi-labs/tera-subnet/issues/22) | CM-22 | `ci: release assets, GHCR images, sandbox-images workflow, runbook` | `lane:ops` | `priority:must` | blocked | CM-15, CM-21 |
| [#23](https://github.com/maziazi-labs/tera-subnet/issues/23) | CM-23 | `feat(empirical): three-arm harness and results.json` | `lane:evidence` | `priority:must` | blocked | CM-16, CM-22 |
| [#24](https://github.com/maziazi-labs/tera-subnet/issues/24) | CM-24 | `docs: reference pages, whitepaper source, README; 1.0.0 gate` | `lane:web` | `priority:must` | blocked | CM-22, CM-23 |
| [#25](https://github.com/maziazi-labs/tera-subnet/issues/25) | CM-25 | `feat(web): Astro scaffold, tokens, routes with fixtures` | `lane:web` | `priority:must` | ready | CM-01 |
| [#26](https://github.com/maziazi-labs/tera-subnet/issues/26) | CM-26 | `feat(web): benchmarks page, SQL diff panel, estimator` | `lane:web` | `priority:must` | blocked | CM-23, CM-25 |
| [#27](https://github.com/maziazi-labs/tera-subnet/issues/27) | CM-27 | `feat(web): network page with live and snapshot modes` | `lane:web` | `priority:must` | blocked | CM-25 |

## Owner actions

These need a person, a wallet, or money. They are labeled `type:owner-action` and are never closed by an agent.

| Issue | Action | Lane | Priority | Status | Blocked by |
| --- | --- | --- | --- | --- | --- |
| [#28](https://github.com/maziazi-labs/tera-subnet/issues/28) | `chore(owner): wallets, subnet registration on test, start-call, hyperparameters` | `lane:ops` | `priority:must` | ready | nothing |
| [#29](https://github.com/maziazi-labs/tera-subnet/issues/29) | `chore(owner): secrets and the release-please org setting` | `lane:ops` | `priority:must` | ready | nothing |
| [#30](https://github.com/maziazi-labs/tera-subnet/issues/30) | `chore(owner): rulesets on main and v* tags` | `lane:ops` | `priority:must` | ready | CM-01 |
| [#31](https://github.com/maziazi-labs/tera-subnet/issues/31) | `chore(owner): repository About, topics, homepage` | `lane:ops` | `priority:should` | ready | nothing |
| [#32](https://github.com/maziazi-labs/tera-subnet/issues/32) | `chore(owner): three free x86_64 miner hosts and the arm64 validator` | `lane:ops` | `priority:must` | blocked | CM-05 |
| [#33](https://github.com/maziazi-labs/tera-subnet/issues/33) | `chore(owner): five interviews with DBAs or database engineers` | `lane:evidence` | `priority:should` | ready | nothing |
| [#34](https://github.com/maziazi-labs/tera-subnet/issues/34) | `chore(owner): pitch deck draft and demo video` | `lane:evidence` | `priority:should` | blocked | CM-23 |
| [#35](https://github.com/maziazi-labs/tera-subnet/issues/35) | `chore(owner): confirm the open decisions D6, D8, D23` | `lane:ops` | `priority:should` | ready | nothing |
| [#36](https://github.com/maziazi-labs/tera-subnet/issues/36) | `chore(owner): HackQuest submission by 2027-01-12 22:59 WIB` | `lane:ops` | `priority:must` | blocked | CM-24, O-07 |

## Order of the releases

`release-gates.toml` holds the train: v0.1.0 after CM-05, v0.2.0 after CM-11 and CM-12, v0.3.0 after CM-21, v0.4.0 after CM-22, v1.0.0-rc.1 and v1.0.0 after CM-24. A release pull request is merged only when `cargo xtask release-check <version>` passes the gate of its row.
