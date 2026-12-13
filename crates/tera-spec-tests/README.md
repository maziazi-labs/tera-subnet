# tera-spec-tests

Test-only crate: protected spec tests, fakes, and the pending-test macro.

- Specification: Dokumentasi.md section 11.
- Work lane: `lane:core`.
- Status: the pending-test macro and the scoring tests of section 11.2 are built by CM-07; the
  adversarial scenarios of section 11.1 and the legacy scan of section 11.3 come with CM-06 and
  CM-08.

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
