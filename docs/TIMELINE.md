# Timeline

The plan of `Dokumentasi.md` section 12.5 as a calendar: what has to be green on which day, which
lanes run in parallel, and what only the owner can do. The dates are the targets of
`release-gates.toml` and the calendar of `Dokumentasi.md` section 12.6. A slip and its reason go
to `docs/FINDINGS.md`.

## The release train

| Version | Target | Gate | What it means |
| --- | --- | --- | --- |
| `0.1.0` | 2026-12-18 | `scripts/check_testnet.sh --skeleton` | one signed round from validator to miner through two sidecars, one `set_weights` accepted on the Bittensor testnet (`test`) |
| `0.2.0` | 2026-12-22 | `cargo nextest run -p tera-scoring -p tera-sql` | the scoring and the SQL guard are green, the pending lines of CM-09 to CM-13 are gone |
| `0.3.0` | 2026-12-31 | `make verify-full` | the Docker integration suite is green, a local round with two miners ends with a round record |
| `0.4.0` | 2027-01-03 | `scripts/check_testnet.sh --soak` | ten rounds, three miners, revealed weights |
| `1.0.0-rc.1` | 2027-01-08 | `cargo xtask sync-docs --check` | the evidence table of the README, the deployed portal, the release assets and the GHCR images |
| `1.0.0` | 2027-01-11 | `make verify-full` | every row above on the release commit, `docs/FINDINGS.md` current, no pending entry left for a Must item |

## The calendar

| Date | Release and gate | What has to be green |
| --- | --- | --- |
| 2026-12-18 | `0.1.0`, gate `scripts/check_testnet.sh --skeleton` | the skeleton of CM-05 is merged; the owner registered the subnet on the Bittensor testnet (`test`) and set the on-chain `weights_version` to `SCORING_VERSION` |
| 2026-12-22 | `0.2.0`, gate `cargo nextest run -p tera-scoring -p tera-sql`, and the HackQuest Checkpoint #2 closes | CM-09 and CM-12 have to be green, and that holds when the release `0.2.0` is green; CM-09 to CM-16 land in this window: the deduplication of CM-10, the tiering of CM-11, the canonical hash of CM-13, the task specs of CM-14, the sandbox of CM-15 and the evaluator of CM-16, and the pending lines of CM-09 to CM-13 are gone |
| 2026-12-31 | `0.3.0`, gate `make verify-full` | the task specs of #14 and the sandbox of #15 are green, the miner service of #19 is green and the evaluator of #16 is green; the Docker integration suite is green and a local round with two miners ends with a round record |
| 2027-01-03 | `0.4.0`, gate `scripts/check_testnet.sh --soak` | the anonymizer of #17 and the maintainability gate of #18 are green, the miner client of #20 and the weight setter of #21 are green; ten rounds with three miners end with revealed weights. The gate needs the three x86_64 miner hosts and the arm64 validator of owner action #32, and the subnet of owner action #28; they have to be ready before 2026-12-23, because the organizer is away from 23 December to 3 January |
| 2027-01-08 and 2027-01-11 | `1.0.0-rc.1`, gate `cargo xtask sync-docs --check`, then `1.0.0`, gate `make verify-full` | the release assets and the GHCR images of #22, the empirical harness of #23, the documentation of #24 and the benchmarks page of #26 are green; the README carries the evidence table and the portal is deployed; every Must item is done, `docs/FINDINGS.md` is current and no pending entry is left |
| 2027-01-12 22:59 WIB | the submission of HackQuest closes | owner action #36 sends the submission, and the pitch deck and the demo video of owner action #34 are done before it; the subnet, the miners, the validator and the portal stay live until the announcement on 2027-01-19 |

## The lanes that run in parallel

One issue per commit of the plan, one pull request per issue, one worktree per issue. Two issues in
the same lane that touch the same files run one after the other.

| Lane | Issues in order | Files |
| --- | --- | --- |
| `lane:core` | CM-03, CM-06, CM-07, CM-08, CM-09, CM-10, CM-11 | `crates/tera-core/**`, `crates/tera-spec-tests/**`, `crates/tera-scoring/src/**` |
| `lane:sql` | CM-12, CM-13, CM-17, CM-18 | `crates/tera-sql/**`, `crates/tera-cli/**` |
| `lane:chain` | CM-04, CM-05, CM-19, CM-20, CM-21 | `sidecar/**`, `crates/tera-sidecar-client/**`, `crates/tera-miner/**`, `crates/tera-validator/**` |
| `lane:sandbox` | CM-15, CM-16 | `crates/tera-sandbox/**`, `deploy/sandbox/**` |
| `lane:ops` | CM-01, CM-02, CM-22 | `xtask/**`, `.github/workflows/pipeline.yml`, `packages/**` |
| `lane:web` | CM-25, CM-26, CM-27 | `web/src/**`, `benchmarks/**` |
| `lane:evidence` | owner actions O-06, O-07, O-09 | `docs/**`, the interviews, the pitch deck |

The dependency graph of `docs/EXECUTION.md` gives the order inside the lanes: the core lane needs
CM-09 before CM-10, and CM-10 before CM-11; the sql lane needs CM-12 before CM-13, CM-17 and
CM-18; the chain lane needs CM-05 before CM-19, CM-05 and CM-16 before CM-20, and CM-11 and CM-20
before CM-21.

## The owner lane

No agent can do these. They are the owner actions of `docs/EXECUTION.md`.

| Issue | Deadline | What it is |
| --- | --- | --- |
| #28 | 2026-12-18 | the wallets, the registration of the subnet on the Bittensor testnet (`test`) with the start call, the hyperparameters of section 2.6, and the on-chain `weights_version` of `SCORING_VERSION` |
| #29 | 2026-12-18 | the secrets of the repository and the release-please setting of the organisation; every expiry date goes to `docs/FINDINGS.md` |
| #35 | 2026-12-22 | the confirmation of the open decisions D6, D8 and D23 of section 15.2 |
| #30 | 2027-01-03 | the rulesets on `main` and on the tags `v*` |
| #31 | 2027-01-03 | the About text, the topics and the homepage of the repository |
| #32 | 2026-12-23 | three free x86_64 miner hosts and the arm64 validator |
| #33 | 2027-01-05 | five interviews with database administrators or database engineers, before the pitch deck is written |
| #34 | 2027-01-10 | the pitch deck draft and the demo video of three to five minutes |
| #36 | 2027-01-12 | the submission of HackQuest |

## What the owner runs

- `PGFIN_HUMAN_UPDATE=1 cargo xtask protect-tests --update --base origin/main` in a terminal: the
  manifest of the protected set is written by a human, never by an agent (section 12.2). The owner
  records it in **every** pull request that changes the protected set, because the protected set
  hashes `crates/tera-spec-tests/**` and every feature rewrites the bodies of the pending tests. A
  pull request without the recorded manifest fails the check of M1, even when the owner approved it
  with the label, and the next push to `main` goes red.
- The release pull request of release-please: it opens on every push to `main` and carries the
  version of the whole repository.
- The live check of the release train: `scripts/check_testnet.sh --skeleton` and
  `scripts/check_testnet.sh --soak`. The CI never runs them.
