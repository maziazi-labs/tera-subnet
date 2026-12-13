# tera-sidecar-client

Spawns and supervises the Python sidecar and speaks JSON lines to it over a Unix socket.

- Specification: Dokumentasi.md section 5.6 and 6.2.
- Work lane: `lane:chain`.
- Status: built by CM-04.

## What is in it

- `Sidecar`: the trait of section 6.2, with `ping`, `sign_request`, `verify_request`, `sync_chain`,
  and `set_weights`.
- `UdsSidecar`: the transport. It keeps a small pool of connections, one request in flight per
  connection, and a time budget of 30 s per command and 120 s for `set_weights`. A pooled connection
  that the sidecar closed is replaced.
- `Supervisor`: spawns the sidecar as a child process, waits for `ping`, restarts it with back-off
  when it exits, and kills it on shutdown, so that no orphan survives.
- `FakeSidecar`: the same protocol from memory, so no Rust test needs Python.
- `allow_caller`: the caller policy of section 6.2. A validator permit is always required and the
  stake must be at least the minimum.

## Check it

```bash
cargo nextest run -p tera-sidecar-client
```

The suite covers the fake, the caller policy, the transport over a real Unix socket, and the frames
of the client against `docs/reference/sidecar-protocol.schema.json`.
