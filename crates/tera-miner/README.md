# tera-miner

Miner binary: axum service, answer cache, and the echo and llm_loop strategies.

- Specification: Dokumentasi.md section 5.1 and section 6.8.
- Work lane: `lane:chain`.
- Status: the walking skeleton of CM-05 is here: the HTTP surface of section 5.1
  (`GET /healthz`, `POST /v1/optimize`), the error envelope of section 5.5, the caller
  policy of section 6.2, and the `echo` strategy of section 6.8. The answer cache and
  the `llm_loop` strategy arrive with CM-19.

The miner reads its configuration from the environment (section 6.9):

| Variable | Meaning |
| --- | --- |
| `PGFIN_NETWORK` | the network, `test`, `finney`, or `local`; no default |
| `PGFIN_NETUID` | the subnet; no default |
| `PGFIN_RUNTIME_DIR` | the directory of the socket of the sidecar |
| `PGFIN_BIND`, `PGFIN_PORT` | the address of the service, `0.0.0.0:8091` by default |
| `PGFIN_STRATEGY` | `echo` for now |
| `PGFIN_MIN_VALIDATOR_STAKE` | the least stake of a caller, `0` by default |
