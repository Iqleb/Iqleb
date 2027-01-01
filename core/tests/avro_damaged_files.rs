use super::avro_support::{
    append_avro_bytes, append_avro_long, csv_cells, record, record_schema, write_avro,
    write_raw_ocf, write_spec_fixture, zigzag,
};
use crate::common::error_fields::{convert_error, tag_text};
use apache_avro::types::Value;
use apache_avro::Codec;
use std::path::PathBuf;

#[test]
fn a_truncated_required_value_is_not_silently_turned_into_null() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing-required-bool.avro");
    write_raw_ocf(
        &path,
        r#"{"type":"record","name":"Required","fields":[{"name":"active","type":"boolean"}]}"#,
        1,
        &[],
    );

    let error = iqleb_core::inspect(&path, None).unwrap_err();
    assert_eq!(error.kind(), "read-failed", "{error}");
    assert!(error.to_string().contains("required Avro value"), "{error}");
}

#[test]
fn a_truncated_nullable_union_tag_is_not_silently_turned_into_null() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing-nullable-union-tag.avro");
    write_raw_ocf(
        &path,
        r#"{"type":"record","name":"Nullable","fields":[{"name":"note","type":["null","string"]}]}"#,
        1,
        &[],
    );

    let error = iqleb_core::inspect(&path, None).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(
        error.to_string().ends_with("a data block is damaged"),
        "{error}"
    );
}

#[test]
fn malformed_and_truncated_inputs_return_errors_without_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let garbage = dir.path().join("garbage.avro");
    std::fs::write(&garbage, b"not an Avro object container").unwrap();

    let valid = dir.path().join("valid.avro");
    write_avro(
        &valid,
        r#"{"type":"record","name":"Row","fields":[{"name":"id","type":"long"}]}"#,
        [record([("id", Value::Long(1))])],
        Codec::Snappy,
    );
    let bytes = std::fs::read(&valid).unwrap();
    let truncated = dir.path().join("truncated.avro");
    std::fs::write(&truncated, &bytes[..bytes.len().saturating_sub(6)]).unwrap();

    for path in [garbage, truncated] {
        let outcome = std::panic::catch_unwind(|| iqleb_core::inspect(&path, None));
        assert!(outcome.is_ok(), "{} panicked", path.display());
        assert!(
            outcome.unwrap().is_err(),
            "{} unexpectedly read",
            path.display()
        );
    }
}

#[test]
fn a_non_record_container_is_rejected_as_non_tabular() {
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("longs.avro");
    write_avro(
        &path,
        r#""long""#,
        [Value::Long(1), Value::Long(2)],
        Codec::Null,
    );
    let error = iqleb_core::inspect(&path, None).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
    assert!(error.to_string().contains("rows are records"), "{error}");
}

#[test]
fn a_value_out_of_range_inside_an_intact_block_is_a_damaged_data_block() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        ("bool", r#""boolean""#, vec![2u8]),
        (
            "enum",
            r#"{"type":"enum","name":"E","symbols":["A","B"]}"#,
            zigzag(5),
        ),
        ("union", r#"["null","int"]"#, zigzag(7)),
        ("union_neg", r#"["null","int"]"#, zigzag(-1)),
        ("int32", r#""int""#, zigzag(1 << 40)),
        (
            "date32",
            r#"{"type":"int","logicalType":"date"}"#,
            zigzag(1 << 40),
        ),
    ];
    for (name, field_type, payload) in cases {
        let path = dir.path().join(format!("{name}.avro"));
        write_raw_ocf(&path, &record_schema(field_type), 1, &payload);
        let error = convert_error(&path);
        assert_eq!(error.kind(), "invalid-data", "{name}: {error}");
        assert!(
            error
                .to_string()
                .ends_with("expected an Avro object container file: a data block is damaged"),
            "{name}: {error}"
        );
        assert_eq!(
            tag_text(&error),
            "avro-data-block-damaged",
            "{name}: {error}"
        );
        let inspected = iqleb_core::inspect(&path, None).unwrap_err();
        assert_eq!(inspected.to_string(), error.to_string(), "{name}");
    }
}

#[test]
fn a_header_with_a_very_large_metadata_map_is_left_to_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let schema = record_schema(r#"{"type":"bytes","logicalType":"uuid"}"#);
    let sync = [0xa5; 16];
    let mut bytes = b"Obj\x01".to_vec();
    append_avro_long(&mut bytes, 2002);
    append_avro_bytes(&mut bytes, b"avro.schema");
    append_avro_bytes(&mut bytes, schema.as_bytes());
    append_avro_bytes(&mut bytes, b"avro.codec");
    append_avro_bytes(&mut bytes, b"null");
    for index in 0..2000 {
        append_avro_bytes(&mut bytes, format!("k{index}").as_bytes());
        append_avro_bytes(&mut bytes, b"");
    }
    append_avro_long(&mut bytes, 0);
    bytes.extend(sync);
    let mut payload = Vec::new();
    append_avro_bytes(&mut payload, &[1; 16]);
    append_avro_long(&mut bytes, 1);
    append_avro_long(&mut bytes, payload.len() as u64);
    bytes.extend(payload);
    bytes.extend(sync);
    let path = dir.path().join("wide_header.avro");
    std::fs::write(&path, bytes).unwrap();

    assert_eq!(csv_cells(&path), ["01010101-0101-0101-0101-010101010101"]);
}

#[test]
fn a_header_with_a_very_large_metadata_total_is_left_to_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let schema = record_schema(r#"{"type":"bytes","logicalType":"uuid"}"#);
    let sync = [0xa5; 16];
    let mut bytes = b"Obj\x01".to_vec();
    append_avro_long(&mut bytes, 4);
    append_avro_bytes(&mut bytes, b"avro.schema");
    append_avro_bytes(&mut bytes, schema.as_bytes());
    append_avro_bytes(&mut bytes, b"avro.codec");
    append_avro_bytes(&mut bytes, b"null");
    for name in [b"p1", b"p2"] {
        append_avro_bytes(&mut bytes, name);
        append_avro_bytes(&mut bytes, &vec![0; 40 << 20]);
    }
    append_avro_long(&mut bytes, 0);
    bytes.extend(sync);
    let mut payload = Vec::new();
    append_avro_bytes(&mut payload, &[1; 16]);
    append_avro_long(&mut bytes, 1);
    append_avro_long(&mut bytes, payload.len() as u64);
    bytes.extend(payload);
    bytes.extend(sync);
    let path = dir.path().join("heavy_header.avro");
    std::fs::write(&path, bytes).unwrap();

    assert_eq!(csv_cells(&path), ["01010101-0101-0101-0101-010101010101"]);
}

#[test]
fn a_file_cut_inside_a_block_or_its_sync_marker_is_refused_as_ending_early() {
    let dir = tempfile::tempdir().unwrap();
    let whole = dir.path().join("whole.avro");
    write_spec_fixture(&whole);
    let bytes = std::fs::read(&whole).unwrap();
    for cut in [
        bytes.len() - 1,
        bytes.len() - 8,
        bytes.len() - 16,
        bytes.len() - 20,
    ] {
        let path = dir.path().join("cut.avro");
        std::fs::write(&path, &bytes[..cut]).unwrap();
        for error in [
            iqleb_core::inspect(&path, None).unwrap_err(),
            convert_error(&path),
        ] {
            assert_eq!(error.kind(), "invalid-data", "{cut}: {error}");
            assert!(
                error.to_string().ends_with(
                    "expected an Avro object container file: the file ends early, so it looks incomplete; download or copy it again"
                ),
                "{cut}: {error}"
            );
            assert_eq!(tag_text(&error), "file-ends-early", "{cut}: {error}");
        }
    }
}

fn header_with(schema: &str, declared_entries: u64) -> Vec<u8> {
    let mut bytes = b"Obj\x01".to_vec();
    append_avro_long(&mut bytes, declared_entries);
    append_avro_bytes(&mut bytes, b"avro.schema");
    append_avro_bytes(&mut bytes, schema.as_bytes());
    append_avro_bytes(&mut bytes, b"avro.codec");
    append_avro_bytes(&mut bytes, b"null");
    append_avro_long(&mut bytes, 0);
    bytes.extend([0x53; 16]);
    append_avro_long(&mut bytes, 1);
    append_avro_long(&mut bytes, 1);
    append_avro_long(&mut bytes, 0);
    bytes.extend([0x53; 16]);
    bytes
}

fn refusals(path: &std::path::Path) -> [iqleb_core::IqlebError; 2] {
    [
        convert_error(path),
        iqleb_core::inspect(path, None).unwrap_err(),
    ]
}

#[test]
fn a_schema_nested_past_the_json_parser_limit_is_refused_as_nesting_too_deep() {
    let dir = tempfile::tempdir().unwrap();
    for depth in [120, 130, 20_000] {
        let nested = (0..depth).fold(r#""long""#.to_string(), |items, _| {
            format!(r#"{{"type":"array","items":{items}}}"#)
        });
        let flat = format!(
            r#"{{"type":"record","name":"r","fields":[{{"name":"b","type":"long"}},{{"type":{nested},"name":"a"}},{{"name":"c","type":"long"}}]}}"#
        );
        let inner = format!(
            r#"{{"type":"record","name":"r","doc":"a \"name\": [","fields":[{{"name":"a","type":{{"type":"record","name":"n","fields":[{{"name":"z","type":{nested}}}]}}}},{{"name":"c","type":"long"}}]}}"#
        );
        for (shape, column, schema) in [("flat", "a", flat), ("inner", "z", inner)] {
            let path = dir.path().join(format!("{shape}{depth}.avro"));
            std::fs::write(&path, header_with(&schema, 2)).unwrap();
            for error in refusals(&path) {
                let text = error.to_string();
                assert!(
                    text.contains(&format!(
                        "Column '{column}' nests deeper than Iqleb can safely process (past 32 levels)"
                    )),
                    "{shape} {depth}: {text}"
                );
            }
        }
    }
}

#[test]
fn the_first_of_two_equally_deep_columns_is_the_one_named() {
    let dir = tempfile::tempdir().unwrap();
    let nested = (0..130).fold(r#""long""#.to_string(), |items, _| {
        format!(r#"{{"type":"array","items":{items}}}"#)
    });
    let schema = format!(
        r#"{{"type":"record","name":"r","fields":[{{"name":"a","type":{nested}}},{{"name":"b","type":{nested}}}]}}"#
    );
    let path = dir.path().join("tie.avro");
    std::fs::write(&path, header_with(&schema, 2)).unwrap();
    for error in refusals(&path) {
        let text = error.to_string();
        assert!(text.contains("Column 'a' nests deeper"), "{text}");
    }
}

#[test]
fn a_deep_column_keeps_its_own_name_beside_a_named_type_and_spaces_before_a_colon() {
    let dir = tempfile::tempdir().unwrap();
    let nested = (0..130).fold(r#""long""#.to_string(), |items, _| {
        format!(r#"{{"type":"array","items":{items}}}"#)
    });
    for (case, field) in [
        (
            "named-type",
            format!(
                r#"{{"name":"a","type":[{{"type":"enum","name":"e","symbols":["x"]}},{nested}]}}"#
            ),
        ),
        ("spaced", format!(r#"{{"name" : "a","type" : {nested}}}"#)),
    ] {
        let schema = format!(r#"{{"type":"record","name":"r","fields":[{field}]}}"#);
        let path = dir.path().join(format!("{case}.avro"));
        std::fs::write(&path, header_with(&schema, 2)).unwrap();
        for error in refusals(&path) {
            let text = error.to_string();
            assert!(text.contains("Column 'a' nests deeper"), "{case}: {text}");
        }
    }
}

#[test]
fn a_shallow_schema_that_is_not_json_is_refused_as_damaged_not_as_too_deep() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("malformed.avro");
    let schema = r#"{"type":"record","name":"r","fields":[{"name":"a","type":}]}"#;
    std::fs::write(&path, header_with(schema, 2)).unwrap();
    for error in refusals(&path) {
        let text = error.to_string();
        assert!(text.contains("the header is damaged"), "{text}");
    }
}

#[test]
fn a_header_metadata_map_with_an_impossible_count_is_refused_as_a_damaged_header() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("meta.avro");
    std::fs::write(&path, header_with(&record_schema(r#""long""#), 1 << 60)).unwrap();
    for error in refusals(&path) {
        let text = error.to_string();
        assert!(text.contains("the header is damaged"), "{text}");
        assert!(!text.contains("apache_avro"), "{text}");
        assert!(!text.contains("max_allocation_bytes"), "{text}");
    }
}

fn unclosed_arrays(count: usize) -> String {
    r#"{"type":"array","items":"#.repeat(count)
}

#[test]
fn the_nesting_scan_stops_at_a_fixed_number_of_open_brackets() {
    let dir = tempfile::tempdir().unwrap();
    let limit = 1 << 20;
    let schema = format!(
        r#"{{"type":"record","name":"r","fields":[{{"name":"a","type":{}"long"{}}},{{"name":"b","type":{}"#,
        "[".repeat(limit),
        "]".repeat(limit),
        "[".repeat(limit + 1),
    );
    let path = dir.path().join("brackets.avro");
    std::fs::write(&path, header_with(&schema, 2)).unwrap();
    for error in refusals(&path) {
        let text = error.to_string();
        assert!(text.contains("Column 'a' nests deeper"), "{text}");
    }
}

#[test]
fn the_nesting_scan_stops_at_a_fixed_number_of_fields() {
    let dir = tempfile::tempdir().unwrap();
    let schema = format!(
        r#"{{"type":"record","name":"r","fields":[{}{{"name":"b","type":{}"#,
        "{},".repeat(1 << 20),
        unclosed_arrays(130),
    );
    let path = dir.path().join("fields.avro");
    std::fs::write(&path, header_with(&schema, 2)).unwrap();
    for error in refusals(&path) {
        let text = error.to_string();
        assert!(text.contains("the header is damaged"), "{text}");
    }
}
