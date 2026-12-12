use tera_core::SPEC_VERSION;

#[test]
fn spec_version_is_set() {
    assert_eq!(SPEC_VERSION, "v3");
}
