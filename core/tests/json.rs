use crate::common::write_file;
use iqleb_core::{convert, ConvertOptions, IqlebError};

#[test]
fn json_read_error_preserves_path_when_invalid() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "corrupt.json", r#"{"not": "an array"}"#);
    let output = dir.path().join("out.parquet");
    let err = convert(&input, &output, &ConvertOptions::default(), |_| {}).unwrap_err();
    assert!(err.to_string().contains("array"), "got: {err}");
    assert!(
        err.to_string().contains(&input.display().to_string()),
        "expected error to contain input path, got: {err}"
    );
    match &err {
        IqlebError::InvalidData { path, .. } => {
            assert_eq!(path, &input.display().to_string());
        }
        other => panic!("expected InvalidData, got {other:?}"),
    }
}

#[test]
fn json_empty_input_preserves_path() {
    let dir = tempfile::tempdir().unwrap();
    for content in ["[]", "  [ ]  "] {
        let input = write_file(dir.path(), "empty.json", content);
        let output = dir.path().join("out.parquet");
        let err = convert(&input, &output, &ConvertOptions::default(), |_| {}).unwrap_err();
        assert!(
            err.to_string().contains(&input.display().to_string()),
            "{content:?}: {err}"
        );
        match &err {
            IqlebError::EmptyInput { path, .. } => {
                assert_eq!(path, &input.display().to_string(), "{content:?}");
            }
            other => panic!("{content:?}: expected EmptyInput, got {other:?}"),
        }
    }
}
