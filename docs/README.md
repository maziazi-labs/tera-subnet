# docs

Source of the public documentation site (`web/`, Astro with Starlight) and the two tracked working
documents.

| Path | Content | Added by |
| --- | --- | --- |
| `EXECUTION.md` | Lanes, waves, dependencies, and the acceptance command of every planned commit. | CM-01 |
| `FINDINGS.md` | Dated findings about CI/CD, the Bittensor SDK, the sandbox, and the toolchain. | the commit that finds one |
| `getting-started/`, `architecture/`, `operators/`, `whitepaper/` | Public pages. | CM-24 |
| `incentive-mechanism/` | The pages of the incentive mechanism: the raw score of a candidate. | CM-09 |
| `reference/` | Generated pages: `cli.md`, `protocol-api.md`, `sidecar-protocol.md`, `core-functions.md`. | `cargo xtask sync-docs` |
| `reference/wire.schema.json` | The JSON Schemas of the wire types of section 5.1. | `cargo xtask gen-schema` |
| `TIMELINE.md` | The calendar of the plan: the release train, the gates, the lanes that run in parallel, and the owner actions with their deadlines. | CM-01a |

Rules for text under `docs/` and `web/`: English with US spelling, no em dash character, the network
is the "Bittensor testnet (`test`)", and none of the phrases listed in `CONTRIBUTING.md` under
"Writing". CI scans for them once the web app exists.
