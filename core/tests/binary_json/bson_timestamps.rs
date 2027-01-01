use super::support::{convert_ok, rows, write};
use crate::common::options::options_for;
use iqleb_core::{convert, ConvertOptions, IqlebError, NoteKind, OutputFormat};
use serde_json::json;

#[test]
fn sub_millisecond_digits_are_noted_by_column_and_refused_as_loss() {
    let dir = tempfile::tempdir().unwrap();
    let source = write(
        dir.path(),
        "ts.csv",
        b"whole,at\n2024-02-29T23:59:59.999,2024-02-29T23:59:59.999999\n\
2024-03-01T00:00:00,1969-12-31T23:59:59.999999\n\
2024-03-01T00:00:01,2024-03-01T00:00:00\n",
    );
    let output = dir.path().join("out.bson");
    let mut options = options_for(OutputFormat::Bson);
    let outcome = convert(&source, &output, &options, |_| {}).unwrap();
    assert_eq!(outcome.note_details.len(), 1);
    assert_eq!(outcome.note_details[0].kind, NoteKind::TimestampPrecision);
    assert_eq!(outcome.note_details[0].columns, ["at"]);
    assert_eq!(outcome.note_details[0].count, Some(2));
    assert_eq!(rows(&output)[0]["at"], json!("2024-02-29T23:59:59.999"));
    assert_eq!(rows(&output)[1]["at"], json!("1969-12-31T23:59:59.999"));

    std::fs::remove_file(&output).unwrap();
    options.fail_on_loss = true;
    let refused = convert(&source, &output, &options, |_| {}).unwrap_err();
    assert!(
        matches!(refused, IqlebError::FidelityLoss { .. }),
        "{refused}"
    );
    assert!(!output.exists());
}

#[test]
fn whole_milliseconds_add_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let source = write(
        dir.path(),
        "ts.csv",
        b"at\n2024-02-29T23:59:59.999\n1969-12-31T23:59:59.001\n2024-03-01T00:00:00\n",
    );
    let output = convert_ok(&source, OutputFormat::Bson);
    let options = ConvertOptions {
        to: OutputFormat::Bson,
        fail_on_loss: true,
        ..Default::default()
    };
    let strict = dir.path().join("strict.bson");
    let outcome = convert(&source, &strict, &options, |_| {}).unwrap();
    assert!(outcome.note_details.is_empty());
    assert_eq!(rows(&output).len(), 3);
}
