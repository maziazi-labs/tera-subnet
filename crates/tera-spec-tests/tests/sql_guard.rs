//! The index rules of the guard of the SQL and the coverage of the corpus
//! (Dokumentasi.md sections 6.3 and 11.4).
//!
//! Every test of this file is pending: the guard is built by CM-12. The body of a pending test
//! panics until the guard lands; the macro of the crate turns that into a pass and fails the
//! run when a pending test starts to pass, so that the line in `tests/pending.toml` goes in the
//! same pull request as the feature (section 12.3).
//!
//! The scenarios of the corpus itself are the cases S5-a, S5-a2, and S5-b of section 11.1, so
//! this file holds the two rules of section 11.4 that no case of section 11.1 covers: the
//! matrix of the index rules, and the coverage of the corpus.
//!
//! The cases are read from `tests/golden/sql_attack_corpus.json` and never written as literals
//! in the tests: the file holds the frozen corpus of the attacks and of the benign queries.

use tera_spec_tests::spec_test;

spec_test!(the_rule_matrix_covers_the_method_and_the_opclass, {
    todo!(
        "tera_sql::check_indexes (CM-12): the index matrix of section 6.3 holds for every method, opclass, and column type: btree takes the listed scalar types with no opclass or text_pattern_ops on text, gin takes jsonb with jsonb_ops or jsonb_path_ops and text with gin_trgm_ops, brin takes int, numeric, date, timestamp, and timestamptz, and gist and hash are always INDEX_NOT_ALLOWED; the include, order, and nulls clauses are refused for gin and brin, and the key expression takes only a plain column, lower on text, and date_trunc on timestamp"
    );
});

spec_test!(the_corpus_covers_every_rule_of_the_guard, {
    todo!(
        "tera_sql::check_query (CM-12): the corpus of tests/golden/sql_attack_corpus.json holds a case for every rule of section 6.3, so that every reason of section 5.5 that the guard can return, SQL_PARSE_ERROR, SQL_MULTI_STATEMENT, SQL_NOT_ALLOWED, SQL_FORBIDDEN_FUNCTION, PARAM_SIGNATURE_MISMATCH, and SQL_TOO_LARGE, is covered by a case"
    );
});
