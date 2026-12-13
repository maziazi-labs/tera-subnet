# tera-validator

Validator binary: round runner, evaluator, miner client, store, and weight setter.

- Specification: Dokumentasi.md section 6.5, section 6.6, and section 8.4.
- Work lane: `lane:sandbox and lane:chain`.
- Status: the walking skeleton of CM-05 is here: the miner client of section 6.6, one
  round, and the weight setter of section 6.6. The evaluator, the store, and the
  sandbox arrive with CM-16, CM-20, and CM-21.

The validator reads its configuration from the environment (section 6.9):

| Variable | Meaning |
| --- | --- |
| `PGFIN_NETWORK` | the network, `test`, `finney`, or `local`; no default |
| `PGFIN_NETUID` | the subnet; no default |
| `PGFIN_RUNTIME_DIR` | the directory of the socket of the sidecar |
| `PGFIN_TARGET` | the `ip:port` of the miner; the first miner of the metagraph by default |
| `PGFIN_ALLOW_PRIVATE_MINERS` | `1` for local development only |
| `PGFIN_MINER_TIMEOUT_MS` | the time budget of one request, `30000` by default |
