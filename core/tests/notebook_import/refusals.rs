use super::support::*;
use iqleb_core::rich_content::{read_notebook, NotebookReadError};
use serde_json::json;

#[test]
fn older_formats_are_refused_by_name() {
    for version in [1, 2, 3] {
        let (code, message) = refusal(json!({"nbformat": version, "worksheets": []}).to_string());
        assert_eq!(code, "unsupported-feature");
        assert!(
            message.contains(&format!("nbformat {version} is not supported")),
            "{message}"
        );
    }
}

#[test]
fn newer_formats_are_refused_by_name() {
    let (code, message) =
        refusal(json!({"nbformat": 5, "nbformat_minor": 0, "cells": []}).to_string());
    assert_eq!(code, "unsupported-feature");
    assert!(message.contains("nbformat 5"), "{message}");
}

#[test]
fn json_that_is_not_a_notebook_is_refused() {
    for source in [
        r#"{"a": 1}"#,
        r#"{"nbformat": "4", "cells": []}"#,
        r#"[1, 2, 3]"#,
        r#""text""#,
        r#"{"nbformat": 4}"#,
        r#"{"nbformat": 4, "cells": {}}"#,
    ] {
        let (code, _) = refusal(source);
        assert_eq!(code, "malformed", "{source}");
    }
}

#[test]
fn invalid_json_is_refused() {
    for source in [
        &b""[..],
        b"{",
        b"{\"nbformat\": 4,}",
        b"\xff\xfe\x00",
        b"not json",
    ] {
        let (code, _) = refusal(source);
        assert_eq!(code, "malformed");
    }
}

#[test]
fn a_notebook_with_nothing_to_show_is_refused() {
    let (code, message) =
        refusal(serde_json::to_vec(&notebook(vec![code_cell("  ", vec![])])).unwrap());
    assert_eq!(code, "unsupported-content");
    assert!(message.contains("no readable text"), "{message}");
}

#[test]
fn deep_nesting_is_refused_before_parsing() {
    let depth = 200;
    let source = format!(
        "{{\"nbformat\":4,\"cells\":[],\"metadata\":{}1{}}}",
        "[".repeat(depth),
        "]".repeat(depth)
    );
    let (code, message) = refusal(source);
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("nesting"), "{message}");
}

#[test]
fn too_many_json_values_are_refused() {
    let mut source = String::from("{\"nbformat\":4,\"cells\":[],\"metadata\":{\"v\":[");
    source.push_str(&"0,".repeat(2_100_000));
    source.push_str("0]}}");
    let (code, message) = refusal(source);
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("JSON values"), "{message}");
}

#[test]
fn too_many_cells_are_refused() {
    let cells = vec![json!({"cell_type": "raw", "metadata": {}, "source": "x"}); 10_001];
    let (code, message) = refusal(serde_json::to_vec(&notebook(cells)).unwrap());
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("cells"), "{message}");
}

#[test]
fn too_many_outputs_are_refused() {
    let outputs = vec![stream("stdout", "x"); 100_001];
    let (code, message) =
        refusal(serde_json::to_vec(&notebook(vec![code_cell("x", outputs)])).unwrap());
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("outputs"), "{message}");
}

#[test]
fn huge_outputs_are_refused_within_the_text_limit() {
    let chunk = "x".repeat(1024 * 1024);
    let outputs = (0..17).map(|_| stream("stdout", &chunk)).collect();
    let (code, message) =
        refusal(serde_json::to_vec(&notebook(vec![code_cell("x", outputs)])).unwrap());
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("text bytes"), "{message}");
}

#[test]
fn a_file_over_the_input_limit_is_refused_before_it_is_read() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let path = dir.path().join("huge.ipynb");
    std::fs::File::create(&path)
        .and_then(|file| file.set_len(64 * 1024 * 1024 + 1))
        .expect("sparse file");
    match read_notebook(&path).expect_err("refused") {
        NotebookReadError::Refused { code, stage, .. } => {
            assert_eq!((code, stage), ("limit-exceeded", "notebook-input"));
        }
        other => panic!("unexpected error {other}"),
    }
}

#[test]
fn a_missing_file_is_an_io_error() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let error = read_notebook(&dir.path().join("absent.ipynb")).expect_err("io");
    assert!(matches!(error, NotebookReadError::Io { .. }));
}

#[test]
fn an_object_that_holds_a_key_twice_is_refused_with_its_place() {
    for (source, key, col) in [
        (
            r#"{"nbformat":4,"cells":[{"cell_type":"raw","source":"first","source":"second"}]}"#,
            "source",
            67,
        ),
        (
            r#"{"nbformat":4,"cells":[{"cell_type":"raw","source":"x"}],"cells":[]}"#,
            "cells",
            64,
        ),
        (
            r#"{"nbformat":4,"metadata":{"a":1,"\u0061":2},"cells":[{"cell_type":"raw","source":"x"}]}"#,
            "a",
            40,
        ),
    ] {
        let (code, message) = refusal(source);
        assert_eq!(code, "malformed");
        assert_eq!(
            message,
            format!("notebook-json: duplicate key '{key}' in an object at line 1, col {col}")
        );
    }
}

#[test]
fn the_same_key_in_different_objects_is_read() {
    let source = r#"{"nbformat":4,"cells":[{"cell_type":"raw","source":"one"},{"cell_type":"raw","source":"two"}]}"#;
    assert_eq!(paragraph_texts(&read_bytes(source).unwrap()).len(), 2);
}
