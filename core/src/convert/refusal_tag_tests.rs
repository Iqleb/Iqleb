use super::admission::address_space_refusal;
use crate::read::html_tables::memory_refusal;
use std::path::Path;

fn tag(error: &crate::IqlebError) -> Option<String> {
    error
        .fields()
        .into_iter()
        .find(|(key, _)| *key == "detailTag")
        .map(|(_, value)| value)
}

#[test]
fn an_address_space_limit_refusal_is_tagged_as_ours() {
    let error = address_space_refusal(
        Path::new("a.csv"),
        "pipeline batch",
        300 << 20,
        256 << 20,
        2,
    );
    assert!(error
        .to_string()
        .contains("the address-space limit (ulimit -v) binds"));
    assert_eq!(
        tag(&error).as_deref(),
        Some("memory-limit-refused"),
        "{error}"
    );
}

#[test]
fn an_html_input_over_the_memory_share_is_tagged_as_ours() {
    let error = memory_refusal(Path::new("a.html"), 1 << 20, 1 << 20).expect("over the share");
    assert!(error.to_string().contains("reading its tables takes about"));
    assert_eq!(
        tag(&error).as_deref(),
        Some("html-tables-refused"),
        "{error}"
    );
}

#[test]
fn a_msgpack_array_past_its_length_field_is_tagged_as_ours() {
    let error = crate::write::binary_json::msgpack_array_length(1 << 32, Path::new("o.msgpack"))
        .expect_err("past u32");
    assert!(error.to_string().contains("at most 2^32 - 1 records"));
    assert_eq!(tag(&error).as_deref(), Some("output-refused"), "{error}");
}

#[test]
fn a_zero_width_parquet_list_is_tagged_as_ours() {
    let error = crate::read::parquet::zero_width_list_refusal(Path::new("a.parquet"), "c");
    assert!(error.to_string().contains("fixed-size list of width 0"));
    assert_eq!(tag(&error).as_deref(), Some("read-refused"), "{error}");
}
