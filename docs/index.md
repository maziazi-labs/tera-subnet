---
title: The documentation of the Tera FinOps subnet
description: "The documentation of the Tera FinOps subnet: the command line, the architecture, the operator runbooks, the incentive mechanism, the whitepaper, and the findings log."
---

The documentation of this repository is written next to the code, so a change of the
implementation and a change of the text arrive in the same pull request. Every page of this
site is a file of the `docs/` directory of the repository, and every file is readable on
GitHub.

## The pages

| Page | What it holds |
| --- | --- |
| [The command line](getting-started/cli.md) | The `tera-finops` commands, the local workflow, and the harness of the empirical run. |
| [The architecture](architecture/overview.md) | The validator, the miner, the sidecar, the sandbox, and the multi-wedge roadmap of the verification kernel. |
| [The operators](operators/index.md) | The runbooks of the validator and of the miner on the Bittensor testnet (`test`). |
| [The incentive mechanism](incentive-mechanism/README.md) | The raw score, the deduplication of the answers, the tiering, the moving average, the weight vector, and the champion reference. |
| [The whitepaper](whitepaper/index.md) | The source of the web whitepaper: the determinism of the measurement, the scoring kernel, the adversarial scenarios, and the roadmap. |
| [The command line reference](reference/cli.md) | The generated help of `tera-finops`. |
| [The findings](FINDINGS.md) | The dated findings about the CI, the SDK, the sandbox, and the audits of the repository. |

## The rules of the text

The text is English with US spelling, plain and direct, with no em dash character, and it
says "Bittensor testnet (`test`)" for the network. The scan of `web/scripts/scan-text.ts`
runs the same rule over `docs/` and `web/` on every pull request that touches them.
