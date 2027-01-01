use super::*;

#[test]
fn an_empty_sheet_or_frame_list_is_empty_input_never_internal() {
    let err = ensure_nonempty(Path::new("empty.db"), 0).unwrap_err();
    assert_eq!(err.kind, "empty-input");
    assert_ne!(err.kind, "internal");
}

#[test]
fn a_nonempty_sheet_or_frame_list_passes() {
    assert!(ensure_nonempty(Path::new("a.xlsx"), 1).is_ok());
}

#[test]
fn an_engine_error_crosses_with_its_kind_message_and_fields() {
    let app = AppError::from(IqlebError::DuplicateColumn {
        name: "id".into(),
        format: None,
    });
    assert_eq!(app.kind, "duplicate-column");
    assert_eq!(
        app.message,
        "Column 'id' appears twice — fix the header row and try again."
    );
    assert_eq!(app.fields.get("name").map(String::as_str), Some("id"));
}

#[test]
fn a_refused_compression_wrapper_crosses_with_its_own_kind() {
    let refusal: IqlebError =
        iqleb_core::InputFormat::from_path(std::path::Path::new("source.parquet.zst"))
            .expect_err("a wrapped Parquet path must be refused")
            .into();
    let app = AppError::from(refusal);
    assert_eq!(app.kind, "unsupported-compressed-input");
    assert_eq!(
        app.fields.get("path").map(String::as_str),
        Some("source.parquet.zst")
    );
    assert!(
        app.message.contains("compression suffix"),
        "{}",
        app.message
    );
}

#[test]
fn every_engine_field_is_keyed_by_its_placeholder_name() {
    let app = AppError::from(IqlebError::DecompressionBomb {
        path: "/tmp/a.csv.gz".into(),
        expanded: "400 GB".into(),
        limit: "64 MiB".into(),
    });
    assert_eq!(app.kind, "decompression-bomb");
    assert_eq!(
        app.fields.get("path").map(String::as_str),
        Some("/tmp/a.csv.gz")
    );
    assert_eq!(
        app.fields.get("expanded").map(String::as_str),
        Some("400 GB")
    );
    assert_eq!(app.fields.get("limit").map(String::as_str), Some("64 MiB"));
}

#[test]
fn an_internal_error_carries_its_detail_as_a_field() {
    let app = internal_error("the converter crashed on this file");
    assert_eq!(app.kind, "internal");
    assert_eq!(
        app.fields.get("detail").map(String::as_str),
        Some("the converter crashed on this file")
    );
    assert_eq!(app.message, "the converter crashed on this file");
}

#[test]
fn a_system_failure_carries_the_path_and_the_system_text_as_a_foreign_detail() {
    let app = system_error(
        AppErrorKind::OpenFailed,
        Path::new("a.parquet"),
        std::io::Error::other("no application is associated"),
    );
    assert_eq!(app.kind, "open-failed");
    assert_eq!(
        app.fields,
        BTreeMap::from(
            [
                ("detail", "no application is associated"),
                ("detailTag", "foreign"),
                ("path", "a.parquet"),
            ]
            .map(|(name, value)| (name.to_string(), value.to_string()))
        )
    );
}

#[test]
fn one_over_cap_folder_is_reported_with_its_own_numbers() {
    let app = fanout_truncated(Path::new("/data/exports"), 9_001, 5_000);
    assert_eq!(app.kind, "fanout-truncated");
    assert_eq!(app.fields.get("total").map(String::as_str), Some("9001"));
    assert_eq!(app.fields.get("cap").map(String::as_str), Some("5000"));
    assert!(app.fields["dir"].contains("exports"));
    assert!(app.message.contains("9001"));
}

#[test]
fn the_ceiling_names_the_part_of_each_input_and_allows_exactly_the_ceiling() {
    for (name, unit) in [
        ("a.gif", "frame"),
        ("a.tiff", "page"),
        ("a.xlsx", "sheet"),
        ("a.sqlite", "table"),
    ] {
        let path = Path::new(name);
        assert!(ensure_fanout_within_ceiling(path, 10_000).is_ok());
        let err = ensure_fanout_within_ceiling(path, 10_001).unwrap_err();
        assert_eq!(err.kind, "fanout-over-ceiling");
        assert_eq!(err.fields["unit"], unit);
        assert_eq!(err.fields["count"], "10001");
        assert_eq!(err.fields["ceiling"], "10000");
    }
}

#[test]
fn fields_serialize_as_a_json_object_keyed_by_name() {
    let app = AppError::from(IqlebError::InvalidRowGroupSize { given: 3 });
    let json = serde_json::to_value(&app).unwrap();
    assert_eq!(json["kind"], "invalid-row-group-size");
    assert_eq!(json["fields"]["given"], "3");
}
