# Contributing to tera-subnet

These rules apply to people and to AI coding agents. CI enforces them; nobody is trusted to remember them. The
technical specification is [`Dokumentasi.md`](Dokumentasi.md). The organization standard for versions is
`maziazi-labs/ci-templates/VERSIONING.md`.

## Start here

1. Read [`README.md`](README.md) (repository map) and the sections of `Dokumentasi.md` named in your issue.
2. Pick an issue labeled `status:ready`. [`docs/EXECUTION.md`](docs/EXECUTION.md) shows which issues can run in
   parallel and which block others.
3. Write the tests first. Make the acceptance command of the issue pass. Paste its output in the pull request.
4. Run `make verify` before you push. Run `make hooks` once to install the local pre-push hook.

## Pull requests

- Every change enters through a pull request that is **squash-merged**. One pull request is one commit on `main`.
  The only exception is the first commit of `main` (an empty commit pushed by the owner).
- Branch names: `<type>/<issue-number>-<short-slug>`, for example `feat/12-sql-guard`.
- The PR title is the commit message and must be a Conventional Commit: `<type>(<scope>): <lowercase description>`.
  Types: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `ci`, `build`, `chore`, `revert`. Breaking change:
  `feat!` or `fix!`.
- Never write an issue or PR number such as `(#12)` in the title. Put `Closes #12` in the body. GitHub appends its
  own number on squash, and a second one makes release-please skip the commit.
- Keep `feat`, `fix`, and `refactor` in separate pull requests where possible. About 400 changed lines is the
  target, excluding fixtures, generated files, and stubs. Say why when a pull request is larger.
- Never merge red. Do not weaken, delete, or skip a test, lint, or CI job to get green.
- Do not push, open pull requests, or comment on issues on behalf of the owner unless the owner asked.

## Versions and releases

- release-please owns versions. Never edit version numbers in `Cargo.toml`, `sidecar/pyproject.toml`,
  `web/package.json`, `CHANGELOG.md`, or `.release-please-manifest.json`, and never create or move a git tag. The
  CI job `no-manual-version` fails otherwise.
- There is one version for the whole repository. Releases follow the train in `release-gates.toml`; the Release PR
  is merged only when `ci gate` is green and the acceptance command of its row has passed (the owner runs live
  checks on a terminal; CI never runs them).
- A change to `crates/tera-scoring/src/**`, to the gate rules, to the sampling text and code, to the canonical or
  plan-shape hash, to `node_count`, to sandbox settings, or to the evaluator, in a `feat`, `fix`, or `perf` pull
  request, must raise `SCORING_VERSION` by one, update `tests/golden/scoring_golden.json`, and update
  `docs/incentive-mechanism/`.
- A change to `crates/tera-cli/src/**`, `crates/tera-scoring/src/**`, or `crates/tera-core/src/wire.rs` must change
  `docs/**` in the same pull request. The label `docs-not-needed` waives this; give the reason in the body.
- Pinning: the organization workflows are pinned to an exact tag (`@v1.5.0`), not to `@v1`. Bump deliberately.
- Rollback: a bad release is fixed forward with a `revert:` pull request and a patch release. Tags are never
  deleted. Image digests recorded in a lock file are never reused.

## Protected paths

These paths cannot be edited to make code pass: `crates/tera-spec-tests/**`, `tests/golden/**`,
`tests/protected.manifest`, `xtask/src/protect.rs`, `.github/CODEOWNERS`, `.github/workflows/**`,
`release-please-config.json`, `release-gates.toml`, `Makefile`, the toolchain and lint configuration files, and the
lint tables of `sidecar/pyproject.toml`.

- If a protected test looks wrong, stop and write the finding in the issue: ID, severity, `file:line`, what is
  wrong, the suggested fix, and a pass criterion that can be run. Do not edit the test.
- A protected change needs the owner: the commit trailer `Protected-Change: <reason>`, and
  `cargo xtask protect-tests --update` run by a human on a terminal with `PGFIN_HUMAN_UPDATE=1`. This is friction,
  not authentication.
- Tests that cover code that does not exist yet are listed in `tests/pending.toml`. Delete the line in the same
  pull request in which the feature lands. Never add a line after the scaffold commit.

## Languages

Rust for everything except the Bittensor SDK. Python only in `sidecar/` and only for the five commands of the
sidecar protocol: no scoring, guard, or policy logic there. TypeScript for `web/`. No Go. Frozen Python evidence
lives in `tooling/prototypes/` and is not imported. The job `language-boundary` fails on any other `.py` file.

## Writing

Repository documents are in English with US spelling. Plain, direct sentences; no promotional words. Public text
under `docs/**` and `web/**` must not contain the em dash character, must say "Bittensor testnet (`test`)", and must
not contain any phrase of this list: `Finney Testnet`, `X-BT-`, `ratchet`, `sqlglot`, `FastAPI`,
`proven equivalent`, `guaranteed`. CI scans for them.

## Secrets

Never put credentials in an issue, a pull request, a log, or a chat. Install a secret with
`pbpaste | tr -d '[:space:]' | gh secret set NAME --repo maziazi-labs/tera-subnet` and write its expiry date in
`docs/FINDINGS.md`. The org setting "Allow GitHub Actions to create and approve pull requests" must stay on for
release-please.

## Evidence

A task is done when its acceptance command was run on the pull request's head commit and the output is in the
pull request. A green full test suite is not evidence for one criterion. If a criterion needs a live service,
money, or a person, say it was not run and label the issue `type:owner-action`. Findings about CI, the SDK, the
sandbox, or the toolchain go to `docs/FINDINGS.md` on the day they are found.
