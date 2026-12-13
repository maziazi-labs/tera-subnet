# tera-spec-tests

Test-only crate: protected spec tests, fakes, and the pending-test macro.

- Specification: Dokumentasi.md section 11.
- Work lane: `lane:core`.
- Status: the pending-test macro and the scoring tests of section 11.2 are built by CM-07; CM-06
  adds the adversarial scenarios of section 11.1 with the test doubles of section 11; the legacy
  scan of section 11.3 comes with CM-08.

## The test doubles

`src/fakes/` holds the doubles of section 11, the seams the pending tests are written against
until the feature they cover lands:

- `FakeSandbox`: the scripted measurement of every parameter set, and the count of the opens, so
  a test can prove that no container was opened for a candidate the guard rejected.
- `FakeChain`: the state of the chain, so `derive_result_seed` answers `SeedError::NotFinalized`
  while the deadline block is not finalized.
- `SqliteExecutor`: an in-memory SQLite database with a toy schema, the unit-test executor of
  the equivalence comparison.
- `results_equal`: the comparison of section 8.4 step 5, shared by every executor. It works on
  text cells, so a comparison never depends on the type of a column.

`FakeSidecar` is not here: it lives in `crates/tera-sidecar-client`, which CM-04 built.

## The pending-test macro

A test that covers code that does not exist yet is listed in `tests/pending.toml`. The macro
`spec_test!` runs such a test while its body panics: the test passes, because the feature is not
there yet. When the feature lands, the body stops panicking, the run fails with

```
now passes: remove scoring_formula::the_test from tests/pending.toml (task T-09)
```

and the implementer deletes the line in the same pull request (Dokumentasi.md section 12.3). A test
that is not listed runs its body as it is, so a panic in it is a real failure.

The id of a test is the name of the file without its extension and the name of the test, for
example `scoring_formula::golden_rows_a_to_g_ungated_and_gated`.

## Check it

```bash
cargo nextest run -p tera-spec-tests
```
