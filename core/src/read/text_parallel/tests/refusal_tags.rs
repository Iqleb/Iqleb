use super::*;

#[test]
fn a_file_changed_while_reading_is_tagged_as_ours() {
    let error = super::super::stamp::changed_while_reading(Path::new("input.csv"));
    assert!(error
        .fields()
        .contains(&("detailTag", "read-interrupted".to_string())));
}
