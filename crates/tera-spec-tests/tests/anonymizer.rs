//! The anonymizer of the SQL (Dokumentasi.md sections 6.4 and 11.4).
//!
//! Every test of this file was pending until the anonymizer landed: the body of a pending test
//! panics until the anonymizer lands; the macro of the crate turns that into a pass and fails
//! the run when a pending test starts to pass, so that the line in `tests/pending.toml`
//! goes in the same pull request as the feature (section 12.3).
//!
//! The cases are read from `tests/golden/anonymizer_cases.json` and never written as literals in
//! the tests: the file holds the frozen cases and the strings that must not survive the
//! anonymisation.

use tera_spec_tests::{golden, spec_test};

use tera_sql::anonymize::{anonymize, deanonymize_sql};
use tera_sql::canonical_hash;

/// The salt of the tests of the spec file.
const SALT: &[u8] = b"the-salt-of-the-spec-tests-of-the-anonymizer";

/// The cases of the anonymizer, as a list.
fn cases() -> Vec<serde_json::Value> {
    golden("anonymizer_cases.json")["cases"]
        .as_array()
        .expect("the cases of the anonymizer are a list")
        .clone()
}

/// The SQL of one case.
fn sql_of(case: &serde_json::Value) -> String {
    case["sql"]
        .as_str()
        .expect("the case holds a SQL")
        .to_string()
}

spec_test!(every_anonymizer_case_hides_the_source, {
    for case in cases() {
        let name = case["name"].as_str().expect("the case holds a name");
        let sql = sql_of(&case);
        let bundle = anonymize(&[], &sql, SALT).expect("the statement anonymises");
        let mut text = bundle.query.clone();
        for statement in &bundle.ddl {
            text.push(' ');
            text.push_str(statement);
        }
        let hidden = text.to_lowercase();
        for forbidden in case["must_not_contain"].as_array().expect("a list") {
            let forbidden = forbidden.as_str().expect("a text");
            assert!(
                !hidden.contains(&forbidden.to_lowercase()),
                "the anonymised statement of the case {name} still holds {forbidden}: {text}"
            );
        }
        if let Some(required) = case.get("must_contain").and_then(|list| list.as_array()) {
            for wanted in required {
                let wanted = wanted.as_str().expect("a text");
                assert!(
                    text.contains(wanted),
                    "the anonymised statement of the case {name} lost {wanted}: {text}"
                );
            }
        }
    }
});

spec_test!(the_json_operator_keys_are_masked, {
    let sql =
        "SELECT payload->>'email', payload->'profile'->>'ssn' FROM accounts WHERE payload ? 'beta'";
    let bundle = anonymize(&[], sql, SALT).expect("the statement anonymises");
    for forbidden in ["email", "ssn", "profile", "beta"] {
        assert!(
            !bundle.query.to_lowercase().contains(forbidden),
            "the anonymised statement still holds {forbidden}: {}",
            bundle.query
        );
    }
    assert!(
        bundle.query.contains('$'),
        "the keys of the JSON operators become parameters: {}",
        bundle.query
    );
});

spec_test!(the_round_trip_keeps_the_canonical_hash, {
    for case in cases() {
        let name = case["name"].as_str().expect("the case holds a name");
        let sql = sql_of(&case);
        let bundle = anonymize(&[], &sql, SALT).expect("the statement anonymises");
        let restored =
            deanonymize_sql(&bundle.query, &bundle.mapping).expect("the statement restores");
        assert_eq!(
            canonical_hash(&restored).expect("the restored statement hashes"),
            canonical_hash(&sql).expect("the original statement hashes"),
            "the round trip of the case {name} keeps the canonical hash"
        );
    }
});

spec_test!(the_anonymizer_is_deterministic_for_one_salt, {
    let sql = "SELECT id, name FROM users WHERE id = 42 AND name LIKE 'a%'";
    let first = anonymize(&[], sql, SALT).expect("the statement anonymises");
    let second = anonymize(&[], sql, SALT).expect("the statement anonymises");
    assert_eq!(first.query, second.query, "one salt gives one statement");
    assert_eq!(first.mapping, second.mapping, "one salt gives one map");
});
