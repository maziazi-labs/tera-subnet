# Findings

Every finding about CI/CD, the Bittensor SDK, the sandbox, or the toolchain is written here on the day it is found, with the evidence and the date, so that it is not debugged twice. Newest first. Format: date, area, finding, evidence, consequence.

## 2026-12-12 (repository initialisation)

| Area | Finding | Evidence | Consequence |
| --- | --- | --- | --- |
| Org CI/CD | `cd-versioning` forwards its `release-type` input to `release-please-action@v5`, and a non-empty `release-type` makes the action build its configuration from the inputs alone (`loadOrBuildManifest`), so `release-please-config.json` is never read: the `extra-files` and the `release-as` of the manifest mode do not apply | template `cd-versioning.yml@v1.5.0`; action source `src/index.ts` (`if (inputs.releaseType)`) and `src/manifest.ts:491`; run `49100986034`, pull request #66 with two files and the version `1.1.0` against `release-as: 0.1.0` | the calling job passes `release-type: ""` (issue #67); the templates are fixed later, and until then every caller of `cd-versioning` that keeps a non-empty `release-type` loses its configuration file |
| Org CI/CD | release-please fails on an `extra-files` entry whose file does not exist | updater behaviour `[U]` | `release-please-config.json` lists only `Cargo.toml`; CM-04 adds `sidecar/pyproject.toml` and CM-25 adds `web/package.json` (protected path, owner-approved) |
| CI | the `sidecar` and `web` jobs need a manifest to build | `pipeline.yml`, job `changes` | both jobs are inert until CM-04 and CM-25; a lane without a manifest cannot fail |
| Repository | the first repository was created with SHA-256 objects, where `actions/checkout` (v4 and v5) cannot check out and the org `pr-title` template is rejected when called | probes on 2026-12-12, `git version 2.56.1` on `ubuntu-24.04` | the owner recreated the repository with SHA-1 objects on 2026-12-12; the pipeline uses `actions/checkout` and the org reusable workflows again |
| Org CI/CD | calling an org reusable workflow from this repository (`secret-scan.yml` and `pr-title.yml` at `@v1.5.0`) is rejected by GitHub validation: the run ends as `startup_failure` with no job | probes on 2026-12-12, on the SHA-256 and on the SHA-1 repository | the pipeline runs the org composite action `secret-scan@v1.5.0` and the title check inline; restoring the `uses:` calls is part of issue #2 once the templates are fixed |
| CI | the third-party actions are pinned to commit SHAs on 2026-12-12 (checkout, paths-filter, rust-cache, install-action, setup-python, setup-uv, setup-node, semantic-pull-request); the org workflows and actions stay on `@v1.5.0` | `git ls-remote <repo> refs/tags/<tag>^{}` | a tag bump is a deliberate one-line change in `pipeline.yml` |
| Tooling | the development machine's global gitignore (`~/.gitignore_global`) excludes `Dokumentasi.md` | `git check-ignore -v Dokumentasi.md` | the specification is tracked with `git add -f`; a fresh clone is unaffected |
| Tooling | `cargo-nextest` is not installed on the development machine | `cargo nextest --version` | CI installs it with `taiki-e/install-action`; local runs used `cargo test --workspace` |

## 2026-12-12

| Area | Finding | Evidence | Consequence |
| --- | --- | --- | --- |
| Bittensor SDK | `bt.set_weights()` defaults to `network="finney"` (mainnet) | `inspect.signature` on `bittensor==11.3.11` | the convenience function is banned; the sidecar fixes the network at start |
| Bittensor SDK | v10 classes `Axon`, `Dendrite`, `Synapse`, `Keypair` do not exist in v11 | `hasattr` checks | use `bt.http_auth`, the `SetWeights` intent, and `ServeAxon` only through the sidecar and `btcli` |
| Bittensor auth | the real scheme is `btauth/1` with `X-Bittensor-*` headers and a nanosecond nonce; default window 10 s past, 2 s future | `bt.http_auth.build_payload` reproduced the documented golden payload; a local HTTP test client, 7 cases | the older header prefix in the source documents is wrong |
| Chain | testnet registration costs τ1.0 and mainnet τ178.9 on this date | `btcli query subnet-registration-cost` | the documented 1,000 TAO default floor is not what the live chain returns |
| Chain | `btcli tx set-hyperparameter` accepts `weights_version` | `--help` output | `SCORING_VERSION` can be coupled to the chain (V-8) |
| Sandbox | PostgreSQL cannot start with `--read-only` or a read-only data directory (`could not create lock file "postmaster.pid"`) | container log | the root filesystem stays writable; writes vanish with `--rm` |
| Sandbox | planner cost differs on every `ANALYZE` unless `default_statistics_target=10000` makes it read the whole table (2M rows) | 5 repeats, regimes A, B, C | statistics are computed once at image build |
| Parser | `pg_query` fingerprints ignore constants and substitute aliases for relation names | `pg_query.rs` README | not usable as the canonical hash (C-25) |
| Parser | `pg_query 18.1.0` embeds the PostgreSQL 18 grammar; the sandbox is PostgreSQL 16 | crate README and version list | R-19 |
| Tooling | zsh does not word-split unquoted variables, so `docker run $FLAGS …` and similar fail with confusing errors | two failed runs | use `bash -c` or explicit arguments in scripts |
| Org CI/CD | a required check that is skipped by workflow-level `paths-ignore` stays pending forever | `maziazi-labs/ci-templates` `EXTENDING.md`, organisation notes | the pipeline uses a `changes` job and job-level `if` (§12.7) |
| Org CI/CD | Release PRs created with `GITHUB_TOKEN` do not start CI | `ci-templates` `VERSIONING.md` | release-dependent jobs chain inside one workflow on `release_created` |
| CI | the secret scan reads an SS58 address next to a name that holds `key` as a `generic-api-key` | the `secrets` job of the pull request of CM-04 | the test doubles carry low-entropy names (`validator-of-uid-7`), never a real address |
| Bittensor SDK | v11 has no `subnet()` any more: the chain is read through named reads (`read("metagraph")`, `read("block_info")`, `read("subnets")`, `read("neurons")`), and the metagraph carries the hyperparameters and the axon of every neuron | the read catalogue of `bt.Subtensor(network="test").reads()` | the sidecar reads the subnet with those reads and keeps the network fixed at start |
