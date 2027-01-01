use crate::common::error_fields::{refuse, tag};
use iqleb_core::{IqlebError, OutputFormat};

fn refused(name: &str, bytes: &[u8], to: OutputFormat) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    refuse(dir.path(), name, bytes, to)
}

#[test]
fn a_geojson_nested_past_the_depth_limit_is_tagged_as_ours() {
    let text = format!("{}{}", "[".repeat(300), "]".repeat(300));
    let error = refused("deep.geojson", text.as_bytes(), OutputFormat::Csv);
    assert!(error.to_string().contains("nested more than 128 levels"));
    assert_eq!(tag(&error).as_deref(), Some("json-refused"), "{error}");
}

#[test]
fn a_wrapped_array_of_non_objects_is_tagged_as_ours() {
    let error = refused(
        "w.json",
        br#"{"results":[1,2],"total":2}"#,
        OutputFormat::Csv,
    );
    assert!(error.to_string().contains("rather than an object"));
    assert_eq!(tag(&error).as_deref(), Some("json-refused"), "{error}");
}

#[test]
fn a_json_array_named_jsonl_is_tagged_as_ours() {
    let error = refused("pretty.jsonl", b"[\n  {\"a\":1}\n]\n", OutputFormat::Csv);
    assert!(error
        .to_string()
        .ends_with("; if this is a complete JSON array, name it .json to read it"));
    assert_eq!(tag(&error).as_deref(), Some("json-refused"), "{error}");
}

#[test]
fn a_binary_json_record_that_cannot_be_read_is_tagged_as_ours() {
    let error = refused(
        "huge.msgpack",
        &[0xdd, 0xff, 0xff, 0xff, 0xff, 0x80],
        OutputFormat::Jsonl,
    );
    assert!(error.to_string().contains("declares 4294967295 elements"));
    assert_eq!(tag(&error).as_deref(), Some("json-refused"), "{error}");
}
