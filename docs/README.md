# docs

Source of the public documentation site (`web/`, Astro with Starlight) and the tracked execution and findings logs.

| Path | Content | Status |
| --- | --- | --- |
| `EXECUTION.md` | Post-`v0.2.0` parallel waves, shared-file locks, lanes, and issue dependency map. | Live |
| `TIMELINE.md` | Release train (`0.1.0` to `1.0.0`), parallel lane calendar, and owner action deadlines. | Live |
| `SCALING_HOSTING.md` | Portable laptop-to-free-cloud hosting and mainnet scaling plan (OCI Always Free, Azure Free, AWS Free Plan, GCP Trial). | Live |
| `FINDINGS.md` | Dated empirical findings about CI/CD, the Bittensor SDK v11, the sandbox, the toolchain, and post-`v0.2.0` audits. | Live |
| `incentive-mechanism/` | Full public documentation of the deterministic scoring kernel: raw score and penalties (`scoring.md`), Sybil deduplication (`dedup.md`), and tiering, moving average, weight vector, and champion reference (`tiers-and-champion.md`). | Live (`v0.2.0`) |
| `reference/wire.schema.json` | Generated JSON Schemas of the wire types of `Dokumentasi.md` section 5.3 (`cargo xtask gen-schema`). | Live |
| `reference/sidecar-protocol.schema.json` | JSON Schema of the five-command Unix-socket sidecar protocol. | Live |
| `index.md` | The landing page of the documentation of the portal. | Added by CM-24 (`#24`) |
| `getting-started/`, `architecture/`, `operators/`, `whitepaper/` | Public portal pages, including the multi-wedge FinOps roadmap (PostgreSQL 16 -> Python 3.12 -> Rust/`PyO3`). | Added by CM-24 (`#24`) |
| `reference/cli.md` | The generated help of `tera-finops` (`cargo xtask sync-docs`). | Added by CM-24 (`#24`) |
| `reference/results.schema.json` | The schema of the three-arm empirical results file. | Added by CM-23 (`#23`) |

Rules for text under `docs/` and `web/`: English with US spelling, plain direct sentences, no em dash character, say "Bittensor testnet (`test`)", and include none of the phrases listed in `CONTRIBUTING.md` under "Writing". CI scans for them on every web and docs change.
