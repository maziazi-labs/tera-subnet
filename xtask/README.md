# xtask

Repository automation, run as `cargo xtask <command>` (alias in `.cargo/config.toml`).

- Specification: Dokumentasi.md section 12. Work lane: `lane:ops`.
- Implemented now: `no-manual-version`, `language-boundary`, `release-check`, `protect-tests` (CM-02; CM-08 records the manifest).
- Stubs that exit 3 unless `--allow-stub` is given: `gen-schema` (CM-03), `scoring-version-check` (CM-09), `sync-docs` and `docs-guard` (CM-24).
- It uses only the standard library, so it adds no dependency to review.
