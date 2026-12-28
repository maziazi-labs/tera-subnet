# Execution

One issue per commit of the plan in `Dokumentasi.md` section 12.5, plus targeted CI fixes and the owner actions that need a person, a wallet, or money. The issue body carries the exact write scope and the acceptance command.

The work is tracked in the version milestones of the repository: [v1.2.0](https://github.com/maziazi-labs/tera-subnet/milestone/1), [v1.3.0](https://github.com/maziazi-labs/tera-subnet/milestone/2), [v1.4.0](https://github.com/maziazi-labs/tera-subnet/milestone/3), and [v1.5.0](https://github.com/maziazi-labs/tera-subnet/milestone/4). The milestones hold the open issues of each version; `docs/TIMELINE.md` maps them to dates, and `release-gates.toml` holds the gate of each release.

## Working rules

1. Pick an issue labeled `status:ready` from the active milestone (`v1.2.0`, then `v1.3.0`, `v1.4.0`, `v1.5.0`). The milestone holds the work list; this file does not copy it.
2. Create one isolated `git worktree` per issue: `git worktree add ../wt-<issue> -b <type>/<issue>-<slug> origin/main`. Never mix two issues in one branch or pull request.
3. Read the sections of `Dokumentasi.md` named in the issue. `Dokumentasi.md` is the normative contract; this file is the operational map.
4. Write the tests first, then the smallest change that makes the issue's acceptance command pass.
5. Open one pull request per issue, squash-merged, with a Conventional Commit title and `Closes #n` in the body (never put `(#n)` in the title).
6. Paste the acceptance command output in the pull request. A green full suite is not evidence for a single criterion.
7. A release pull request is merged only when `cargo xtask release-check <version>` passes the gate of its row in `release-gates.toml`.

## File locks

Lanes run in parallel (`lane:core`, `lane:sql`, `lane:sandbox`, `lane:chain`, `lane:ops`, `lane:web`, `lane:evidence`), subject to these merge-time locks. Rebase onto `origin/main` right before squash-merge.

1. **Protected set** (`crates/tera-spec-tests/**`, `tests/golden/**`, `tests/protected.manifest`, `tests/pending.toml`, `xtask/src/protect.rs`, `.github/CODEOWNERS`, `.github/workflows/**`, `release-please-config.json`, `release-gates.toml`, `Makefile`, the toolchain and lint configuration files, and the lint tables of `sidecar/pyproject.toml`): a change needs the owner's `tests-change-approved` label or a `Protected-Change: <reason>` commit trailer, and the owner runs `PGFIN_HUMAN_UPDATE=1 cargo xtask protect-tests --update --base origin/main` on an interactive terminal to re-record `tests/protected.manifest`. Worktrees can implement in parallel; the manifest re-record is the serialized step.
2. **`crates/tera-validator/src/{main,round,evaluator}.rs`**: `#127` and `#128` in `v1.2.0`, then `#139` and `#140` in `v1.3.0` share the validator spine. Run them one at a time and rebase after each merge.
3. **`crates/tera-tasks/src/generator/**`**: `#136`, `#137`, and `#138` in `v1.3.0` share the directory (`#138` edits ranges only). Run them in sequence.
4. **`crates/tera-scoring/**`**: `#139` and `#140` in `v1.3.0` share the crate (`#140` edits `constants.rs` only). Run `#139` first.
5. **`crates/tera-cli/**` and `docs/reference/cli.md`**: `#146`, `#147`, and `#148` in `v1.4.0` overlap. Run them one at a time and run `cargo xtask sync-docs` after each.
6. **`Dokumentasi.md`**: `#131` in `v1.2.0` and `#135` in `v1.3.0`. Run them in sequence.
7. **`docs/**`, `docs/FINDINGS.md`, and `benchmarks/network.json`**: `#126`, `#131`, `#134`, `#143`, `#146` to `#149`, `#152`, and `#153` rewrite or append to the same files. Rebase before merge.
