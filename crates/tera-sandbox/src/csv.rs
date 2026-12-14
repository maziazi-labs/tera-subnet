//! The reader of the comma separated output of `psql` (Dokumentasi.md section 8.1).
//!
//! The output of `psql --csv` writes a `NULL` as an empty field and an empty string as
//! `""`, so the reader tells the two apart.

/// The records of a comma separated text.
///
/// Every record holds its fields; a field that PostgreSQL wrote as `NULL` is `None`, and a
/// field that PostgreSQL wrote as a value is `Some`.
#[must_use]
pub fn parse_records(text: &str) -> Vec<Vec<Option<String>>> {
    let characters: Vec<char> = text.chars().collect();
    let mut records = Vec::new();
    let mut at = 0;
    while at < characters.len() {
        let mut record: Vec<Option<String>> = Vec::new();
        loop {
            let mut value = String::new();
            let mut quoted = false;
            if at < characters.len() && characters[at] == '"' {
                quoted = true;
                at += 1;
                while at < characters.len() {
                    if characters[at] == '"' {
                        let next = at + 1;
                        if next < characters.len() && characters[next] == '"' {
                            value.push('"');
                            at += 2;
                            continue;
                        }
                        at += 1;
                        break;
                    }
                    value.push(characters[at]);
                    at += 1;
                }
            } else {
                while at < characters.len() && characters[at] != ',' && characters[at] != '\n' {
                    value.push(characters[at]);
                    at += 1;
                }
            }
            if quoted {
                record.push(Some(value));
            } else if value.is_empty() {
                record.push(None);
            } else {
                record.push(Some(value));
            }
            if at < characters.len() && characters[at] == ',' {
                at += 1;
                continue;
            }
            if at < characters.len() && characters[at] == '\n' {
                at += 1;
                if at < characters.len() && characters[at] == '\r' {
                    at += 1;
                }
            }
            break;
        }
        records.push(record);
    }
    records
}

#[cfg(test)]
mod tests {
    use super::parse_records;

    #[test]
    fn a_null_is_an_empty_field_and_an_empty_string_is_quoted() {
        let records = parse_records("1,\"\",\n");
        assert_eq!(records.len(), 1, "the text holds one record");
        assert_eq!(
            records[0],
            vec![Some("1".to_string()), Some(String::new()), None],
            "the empty string is a value and the empty field is a null"
        );
    }

    #[test]
    fn a_quoted_field_holds_a_comma_and_a_quote() {
        let records = parse_records("\"a,b\",\"c\"\"d\"\n");
        assert_eq!(
            records[0],
            vec![Some("a,b".to_string()), Some("c\"d".to_string())],
            "the quoted field holds the separator and the doubled quote"
        );
    }

    #[test]
    fn a_text_without_a_record_holds_no_record() {
        assert!(
            parse_records("").is_empty(),
            "the empty text holds no record"
        );
    }
}
