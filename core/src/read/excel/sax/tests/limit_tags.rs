use super::super::window::window_exceeded;

#[test]
fn a_cell_over_the_xml_window_is_tagged_as_ours() {
    let error = window_exceeded(100);
    assert!(
        error.to_string().contains("one sheet cell exceeds"),
        "{error}"
    );
    assert!(error
        .fields()
        .contains(&("detailTag", "workbook-over-limit".to_string())));
}
