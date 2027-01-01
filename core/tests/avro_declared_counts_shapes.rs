use super::avro_declared_counts::{
    convert_jsonl, in_child_with_budget, nested_payload, row_schema,
};
use super::avro_support::{append_avro_long, write_raw_ocf};

fn assert_needs_memory(path: &std::path::Path, label: &str) {
    let error = convert_jsonl(path).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{label}: {error}");
    assert!(
        error
            .to_string()
            .contains("Avro arrays and maps of items with no bytes"),
        "{label}: {error}"
    );
}

fn union_chain(levels: usize) -> String {
    let mut schema = r#"{"type":"array","items":{"type":"array","items":"null"}}"#.to_string();
    for level in 0..levels {
        schema = format!(
            r#"["null",{{"type":"record","name":"L{level}","fields":[{{"name":"n","type":{schema}}}]}}]"#
        );
    }
    schema
}

#[test]
fn a_chain_of_unions_deeper_than_the_gate_cutoff_is_still_charged() {
    if !in_child_with_budget(256) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for levels in [10usize, 16, 18, 28] {
        let path = dir.path().join(format!("chain{levels}.avro"));
        let schema = row_schema(&format!(r#"{{"name":"v","type":{}}}"#, union_chain(levels)));
        let mut payload = vec![2; levels];
        payload.extend(nested_payload(1500, 2000, &[]));
        write_raw_ocf(&path, &schema, 1, &payload);
        assert_needs_memory(&path, &format!("{levels} levels"));
    }
}

#[test]
fn field_name_bytes_count_in_full() {
    if !in_child_with_budget(256) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("names-full.avro");
    let fields = (0..100)
        .map(|index| {
            format!(
                r#"{{"name":"f{index}_{}","type":"null"}}"#,
                "x".repeat(2000)
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let item = format!(r#"{{"type":"record","name":"Wide","fields":[{fields}]}}"#);
    let schema = row_schema(&format!(
        r#"{{"name":"v","type":{{"type":"array","items":{item}}}}}"#
    ));
    let mut payload = Vec::new();
    append_avro_long(&mut payload, 900);
    append_avro_long(&mut payload, 0);
    write_raw_ocf(&path, &schema, 1, &payload);
    assert_needs_memory(&path, "names counted in full");
}
