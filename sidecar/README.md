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

## Run it

```bash
uv sync --all-extras
python -m tera_sidecar --socket "$PGFIN_RUNTIME_DIR/sidecar.sock" --network test
```

The network has no default: the sidecar starts only when it is told which network it is on. The
wallet password is read by the SDK from `BT_WALLET_PASSWORD_FILE` only.

## Check it

```bash
uv run pytest -q
uv run ruff check .
uv run ruff format --check .
uv run radon cc src -n C
```

The Python suite covers the golden vectors of `tests/golden/btauth_vectors.json`, a fake chain, and
the frames of the protocol. The JSON Schema of the protocol lives in
`docs/reference/sidecar-protocol.schema.json`; the Rust suite checks its frames against the same
file.

## The protocol

One JSON object per line, UTF-8, at most 1 MiB per line. A request names a command:

```json
{"v": 1, "id": 1, "cmd": "ping", "args": {}}
```

The answer repeats the id and carries either a result or an error:

```json
{"v": 1, "id": 1, "ok": true, "result": {"sdk_version": "11.3.11", "network": "test", "hotkey_ss58": "5abc"}}
```

```json
{"v": 1, "id": 1, "ok": false, "error": {"code": "AUTH_STALE", "message": "outside the window"}}
```

The socket lives in a directory of mode 0700 and has mode 0600. One request is in flight per
connection; the connection stays open until the client closes it.
