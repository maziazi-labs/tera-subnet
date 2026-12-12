# Prototype evidence scripts

Scripts behind the `[V]` tags in `Dokumentasi.md`. Run on 2026-12-12 (Python 3.12.10, macOS host, Docker via Colima aarch64).
They are evidence, not production code: copy ideas into `src/pgfinops/`, do not import from here.

| Directory | Backs claim |
| --- | --- |
| `bittensor/` | btauth/1 golden payload, FastAPI signed round-trip (7 cases), scoring golden values |
| `sql/` | sqlglot anonymizer round-trip, canonical hash, allow-list guard (46 cases), sqlfluff gate |
| `postgres/` | EXPLAIN determinism regimes A/B/C, `benchmark_queries_check.sql` (the five task queries plan on PG 16.16 with empty tables) |
| `profiler/` | tracemalloc + sys.monitoring two-pass experiment (Phase 2) |
| `sandbox_image/` | image with baked PGDATA, per-candidate container isolation, `--read-only` failure |
