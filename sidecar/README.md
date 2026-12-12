# sidecar

The Python process that owns every call into the Bittensor SDK. The Rust binaries never import the
SDK; they spawn this process and talk to it over a Unix socket with JSON lines
(`Dokumentasi.md` sections 5.6 and 6.2).

- Distribution `tera-sidecar`, import `tera_sidecar`, Python `>=3.12,<3.13`, `bittensor==11.3.11`.
- Five commands and nothing else: `ping`, `sign_request`, `verify_request`, `sync_chain`, `set_weights`.
- No scoring, guard, or policy logic lives here. The job `language-boundary` fails on a `.py` file
  outside `sidecar/` and `tooling/prototypes/`.

CM-04 adds `pyproject.toml`, `src/tera_sidecar/`, and `tests/`. The pipeline job `sidecar` starts
running when `pyproject.toml` exists.
