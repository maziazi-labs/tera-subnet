# Timeline

The plan of `Dokumentasi.md` section 12.5 as a calendar: which version milestone is due on which day, what has to be green, and what only the owner can do. The milestones on GitHub hold the open issues of each version; the dates are the targets of `release-gates.toml`. A slip and its reason go to `docs/FINDINGS.md`.

## The release train

`release-gates.toml` keeps the finished rows (`0.1.0` to `1.0.0`) as history. The open milestones are:

| Version | Target | Milestone | Gate | What it means |
| --- | --- | --- | --- | --- |
| `1.2.0` | 2026-12-30 | [v1.2.0](https://github.com/maziazi-labs/tera-subnet/milestone/1) | `scripts/check_testnet.sh --soak` | Live on the Bittensor testnet (`test`): a registered netuid, a validator that runs round after round, installable releases, and ten recorded rounds with three miners. |
| `1.3.0` | 2027-01-07 | [v1.3.0](https://github.com/maziazi-labs/tera-subnet/milestone/2) | `scripts/check_testnet.sh --soak` | A new task every round and a simpler incentive: a seeded task generator replaces the five fixed tasks, and the champion, the plateau rule, and the tiers go away. Cut line: if the generator is not merged by 2027-01-08, submit with the `v1.2.0` tasks and state the limit openly. |
| `1.4.0` | 2027-01-13 | [v1.4.0](https://github.com/maziazi-labs/tera-subnet/milestone/3) | `jq -e '.' benchmarks/results.json` | Evidence and a first user: the pre-registered experiment is run and published whatever its result, and one person outside the project uses the local verifier on a real query. |
| `1.5.0` | 2027-01-18 | [v1.5.0](https://github.com/maziazi-labs/tera-subnet/milestone/4) | `make verify-full` | Submission: public pages match the code, the deck and the video are done, and the HackQuest entry is sent one day before the deadline of 2027-01-19 22:59 WIB. |

## The calendar

| Dates | Milestone | What has to be green |
| --- | --- | --- |
| 2026-12-26 to 2026-12-30 | `v1.2.0` | The subnet is registered on the Bittensor testnet (`test`) with its hyperparameters, one `x86_64` validator host and three miner hosts run, a release is published with its assets and public images, the validator runs round after round in one process, and ten live rounds with three miners are recorded. |
| 2026-12-31 to 2027-01-07 | `v1.3.0` | The seeded task generator replaces the five fixed tasks, the champion, the plateau rule, and the tiers are removed, the validator plays a generated task every round, and the owner releases `v1.3.0` and runs ten rounds with generated tasks. Cut line: 2027-01-08. |
| 2027-01-08 to 2027-01-13 | `v1.4.0` | The pre-registered experiment is run and its result is published as it is, and one person outside the project uses the local verifier on a real query. |
| 2027-01-14 to 2027-01-18 | `v1.5.0` | Public pages match the code, the pitch deck and the demo video are done, and the HackQuest entry is sent one day before the deadline. |
| 2027-01-19 22:59 WIB | Deadline | The HackQuest submission closes. |
| 2027-01-19 to 2027-01-23 | After submission | Keep the subnet, the miners, the validator, and the portal live until the results are announced on 2027-01-23. |

## The lanes that run in parallel

One issue per commit of the plan, one pull request per issue, one `git worktree` per issue. See `docs/EXECUTION.md` for the file locks.

| Lane | Issues by milestone | Primary files |
| --- | --- | --- |
| `lane:ops` | `#126`, `#129`, `#131`, `#132`, `#133` (`v1.2.0`); `#153`, `#154`, `#157` (`v1.5.0`) | `release-gates.toml`, `docs/EXECUTION.md`, `docs/TIMELINE.md`, `deploy/testnet.md`, `.github/**` |
| `lane:core` | `#135`, `#139`, `#141` (`v1.3.0`) | `Dokumentasi.md`, `crates/tera-scoring/**`, `crates/tera-validator/**` |
| `lane:sql` | `#136`, `#137` (`v1.3.0`); `#147` (`v1.4.0`) | `crates/tera-tasks/src/generator/**`, `crates/tera-cli/src/verify/**` |
| `lane:sandbox` | `#127` (`v1.2.0`); `#138` (`v1.3.0`); `#146` (`v1.4.0`) | `crates/tera-sandbox/**`, `xtask/src/calibrate.rs`, `crates/tera-cli/**` |
| `lane:chain` | `#128`, `#130`, `#134` (`v1.2.0`); `#140`, `#142`, `#143` (`v1.3.0`) | `crates/tera-validator/src/**`, `crates/tera-miner/**`, `crates/tera-sidecar-client/**` |
| `lane:web` | `#150` (`v1.4.0`); `#152` (`v1.5.0`) | `web/src/**`, `docs/**` |
| `lane:evidence` | `#144`, `#145`, `#148`, `#149`, `#151` (`v1.4.0`); `#155`, `#156` (`v1.5.0`) | `benchmarks/**`, `.github/workflows/empirical.yml`, `INTERVIEWS.md` |

## The owner lane

No agent can do these. They are labeled `type:owner-action` and are never closed by an agent.

| Issue | Deadline | What it is |
| --- | --- | --- |
| `#126` | 2026-12-30 (`v1.2.0`) | register the subnet on the Bittensor testnet (`test`) and set its hyperparameters with four coldkeys |
| `#129` | 2026-12-30 (`v1.2.0`) | publish a release with its assets and public images |
| `#133` | 2026-12-30 (`v1.2.0`) | start one `x86_64` validator host and three miner hosts |
| `#134` | 2026-12-30 (`v1.2.0`) | release `v1.2.0` and record ten live rounds |
| `#143` | 2027-01-07 (`v1.3.0`) | release `v1.3.0` and run ten rounds with generated tasks |
| `#144` | 2027-01-13 (`v1.4.0`) | talk to five PostgreSQL users and find the first one |
| `#149` | 2027-01-13 (`v1.4.0`) | run the experiment and publish the result as it is |
| `#151` | 2027-01-13 (`v1.4.0`) | one person outside the project uses the verifier |
| `#154` | 2027-01-18 (`v1.5.0`) | fill in the repository description, topics, and homepage |
| `#155` | 2027-01-18 (`v1.5.0`) | write the pitch deck and the go-to-market page |
| `#156` | 2027-01-18 (`v1.5.0`) | record the demo video |
| `#157` | 2027-01-18 (`v1.5.0`) | submit on HackQuest one day before the deadline of 2027-01-19 22:59 WIB |
| `#35` | open | confirm the open decisions D6, D8, and D23 |

## What the owner runs

- `PGFIN_HUMAN_UPDATE=1 cargo xtask protect-tests --update --base origin/main` in an interactive terminal on every pull request that changes a protected path (section 12.2). Without the re-recorded manifest, `main` goes red after merge.
- The release pull request of `release-please` on `main` (carrying the repository version across `Cargo.toml`, `Cargo.lock`, `sidecar/pyproject.toml`, and `web/package.json`).
- Live checks on the Bittensor testnet (`test`): `scripts/check_testnet.sh --skeleton` and `scripts/check_testnet.sh --soak`. CI never runs live chain checks.
