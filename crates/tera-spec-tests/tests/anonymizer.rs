//! The anonymizer of the SQL (Dokumentasi.md sections 6.4 and 11.4).
//!
//! Every test of this file is pending: the anonymizer is built by CM-17. The body of a pending
//! test panics until the anonymizer lands; the macro of the crate turns that into a pass and
//! fails the run when a pending test starts to pass, so that the line in `tests/pending.toml`
//! goes in the same pull request as the feature (section 12.3).
//!
//! The cases are read from `tests/golden/anonymizer_cases.json` and never written as literals in
//! the tests: the file holds the frozen cases and the strings that must not survive the
//! anonymisation.

use tera_spec_tests::spec_test;

spec_test!(every_anonymizer_case_hides_the_source, {
    todo!(
        "tera_sql::anonymize (CM-17): every case of tests/golden/anonymizer_cases.json hides the strings of its must_not_contain list, and the output holds no original identifier, comment, or literal"
    );
});

spec_test!(the_json_operator_keys_are_masked, {
    todo!(
        "tera_sql::anonymize (CM-17): the string operands of the JSON operators are masked, so that a key such as the one of a JSONB literal does not survive the anonymisation"
    );
});

spec_test!(the_round_trip_keeps_the_canonical_hash, {
    todo!(
        "tera_sql::deanonymize_sql (CM-17): canonical_hash(deanonymize(anonymize(x))) is canonical_hash(x), for every case of the fixture"
    );
});

spec_test!(the_anonymizer_is_deterministic_for_one_salt, {
    todo!(
        "tera_sql::anonymize (CM-17): the anonymisation of one input with one salt always gives the same output"
    );
});
