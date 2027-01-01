use super::errors::read_error;
use arrow::error::ArrowError;
use std::path::Path;

#[test]
fn the_element_limit_refusal_is_tagged_as_ours() {
    let error = read_error(
        Path::new("a.orc"),
        ArrowError::ParseError("element limit".into()),
    );
    let tag = error
        .fields()
        .into_iter()
        .find(|(key, _)| *key == "detailTag")
        .map(|(_, value)| value);
    assert_eq!(tag.as_deref(), Some("batch-over-budget"), "{error}");
}
