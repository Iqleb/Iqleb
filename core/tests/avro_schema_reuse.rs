use super::avro_support::{
    schema_reusing_a_record, schema_reusing_a_record_through, schema_with_chained_reuse,
    schema_with_nested_reuse, write_raw_ocf, zigzag,
};
use crate::common::options::options_for;
use iqleb_core::OutputFormat;

const FAN: u32 = 2;

fn expected_json(depth: u32) -> String {
    if depth == 0 {
        return r#"{"x":5}"#.to_string();
    }
    let inner = expected_json(depth - 1);
    let fields = (0..FAN)
        .map(|index| format!(r#""f{index}":{inner}"#))
        .collect::<Vec<_>>()
        .join(",");
    format!("{{{fields}}}")
}

#[test]
fn a_record_reused_in_several_fields_still_converts_with_every_use_expanded() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reuse.avro");
    let depth = 6;
    let payload = zigzag(5).repeat(FAN.pow(depth) as usize);
    write_raw_ocf(&path, &schema_with_nested_reuse(FAN, depth), 1, &payload);
    let output = dir.path().join("reuse.jsonl");
    iqleb_core::convert(&path, &output, &options_for(OutputFormat::Jsonl), |_| {}).unwrap();
    assert_eq!(
        std::fs::read_to_string(output).unwrap().trim_end(),
        format!(r#"{{"v":{}}}"#, expected_json(depth))
    );
}

#[test]
fn reuse_exactly_at_the_limit_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("at-limit.avro");
    write_raw_ocf(&path, &schema_reusing_a_record(544, 480, 0), 0, &[]);
    iqleb_core::inspect(&path, None).unwrap();
}

#[test]
fn reuse_one_node_over_the_limit_is_refused_naming_count_and_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("over-limit.avro");
    write_raw_ocf(&path, &schema_reusing_a_record(544, 480, 1), 0, &[]);
    let error = iqleb_core::inspect(&path, None).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
    let text = error.to_string();
    assert!(text.contains("262145") && text.contains("262144"), "{text}");
}

#[test]
fn reuse_through_an_array_item_a_map_value_or_a_union_branch_counts_at_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    for container in ["array", "map", "union"] {
        let at_limit = dir.path().join(format!("{container}-at-limit.avro"));
        write_raw_ocf(
            &at_limit,
            &schema_reusing_a_record_through(container, 544, 480, 0),
            0,
            &[],
        );
        iqleb_core::inspect(&at_limit, None).unwrap();
        let over = dir.path().join(format!("{container}-over-limit.avro"));
        write_raw_ocf(
            &over,
            &schema_reusing_a_record_through(container, 544, 480, 1),
            0,
            &[],
        );
        let error = iqleb_core::inspect(&over, None).unwrap_err();
        assert_eq!(error.kind(), "invalid-data", "{container}: {error}");
        assert!(error.to_string().contains("262145"), "{container}: {error}");
    }
}

#[test]
fn a_count_past_the_range_of_a_counter_is_refused_not_wrapped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overflow.avro");
    write_raw_ocf(&path, &schema_with_chained_reuse(3, 45), 0, &[]);
    let (sender, receiver) = std::sync::mpsc::channel();
    let inspected = path.clone();
    std::thread::spawn(move || {
        let _ = sender.send(iqleb_core::inspect(&inspected, None));
    });
    let error = receiver
        .recv_timeout(std::time::Duration::from_secs(30))
        .expect("the reuse count finishes in bounded time")
        .unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
    assert!(
        error.to_string().contains("18446744073709551615"),
        "{error}"
    );
}
