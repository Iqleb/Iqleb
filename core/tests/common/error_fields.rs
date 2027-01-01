use super::options::options_for;
use iqleb_core::{convert, IqlebError, OutputFormat};
use std::path::Path;

pub fn tag(error: &IqlebError) -> Option<String> {
    field(error, "detailTag")
}

pub fn tag_text(error: &IqlebError) -> String {
    field_text(error, "detailTag")
}

pub fn field(error: &IqlebError, name: &str) -> Option<String> {
    error
        .fields()
        .into_iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}

pub fn field_text(error: &IqlebError, name: &str) -> String {
    field(error, name).unwrap_or_default()
}

pub fn field_in<'a>(fields: &'a [(&'static str, String)], name: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.as_str())
}

pub fn required_field<'a>(fields: &'a [(&'static str, String)], name: &str) -> &'a str {
    fields
        .iter()
        .find(|(field, _)| *field == name)
        .map(|(_, value)| value.as_str())
        .unwrap_or_else(|| panic!("missing field {name} in {fields:?}"))
}

pub fn assert_tag(error: &IqlebError, expected: &str, sentence: &str) {
    assert!(error.to_string().contains(sentence), "{error}");
    assert_eq!(tag(error).as_deref(), Some(expected), "{error}");
}

pub fn assert_duplicate(error: &IqlebError, field: &str) {
    match error {
        IqlebError::DuplicateColumn { name, .. } => assert_eq!(
            name, field,
            "the error must name the ambiguous field, not just report one"
        ),
        other => panic!("expected DuplicateColumn, got: {other}"),
    }
    assert_eq!(error.kind(), "duplicate-column");
}

pub fn convert_error(path: &Path) -> IqlebError {
    let options = options_for(OutputFormat::Csv);
    convert(path, &path.with_extension("csv"), &options, |_| {}).unwrap_err()
}

pub fn refuse(dir: &Path, name: &str, bytes: &[u8], to: OutputFormat) -> IqlebError {
    let input = dir.join(name);
    std::fs::write(&input, bytes).unwrap();
    let options = options_for(to);
    convert(&input, &dir.join("out.bin"), &options, |_| {}).expect_err("must be refused")
}
