use crate::common::{run_on, stderr_of, write_file};

const NOTES: [&str; 2] = [
    "Changed column types: opens time-millis -> text",
    "Lost detail in columns: utc timestamp-millis -> naive (UTC instants)",
];

fn long(value: i64) -> Vec<u8> {
    let mut n = ((value << 1) ^ (value >> 63)) as u64;
    let mut out = Vec::new();
    while n & !0x7f != 0 {
        out.push((n & 0x7f) as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
    out
}

fn text(value: &[u8]) -> Vec<u8> {
    [long(value.len() as i64), value.to_vec()].concat()
}

fn avro_row(fields: &str, row: Vec<u8>) -> Vec<u8> {
    let schema = format!(r#"{{"type":"record","name":"Row","fields":[{fields}]}}"#);
    let sync = [0u8; 16];
    let mut file = b"Obj\x01".to_vec();
    file.extend(long(2));
    file.extend(text(b"avro.schema"));
    file.extend(text(schema.as_bytes()));
    file.extend(text(b"avro.codec"));
    file.extend(text(b"null"));
    file.extend(long(0));
    file.extend(sync);
    file.extend(long(1));
    file.extend(long(row.len() as i64));
    file.extend(row);
    file.extend(sync);
    file
}

fn times_avro() -> Vec<u8> {
    avro_row(
        r#"{"name":"utc","type":{"type":"long","logicalType":"timestamp-millis"}},
        {"name":"opens","type":{"type":"int","logicalType":"time-millis"}}"#,
        [long(1_790_000_000_000), long(32_400_000)].concat(),
    )
}

fn decimal_and_time_avro() -> Vec<u8> {
    avro_row(
        r#"{"name":"amount","type":{"type":"bytes","logicalType":"decimal","precision":20,"scale":2}},
        {"name":"opens","type":{"type":"int","logicalType":"time-millis"}}"#,
        [text(&[0x00, 0x96]), long(32_400_000)].concat(),
    )
}

#[test]
fn a_typed_input_reports_its_changed_columns_in_json_and_on_stderr() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "times.avro", times_avro());

    let output = run_on(&["convert", "--json", "--to", "parquet"], &input);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["results"][0]["status"], "converted", "{value}");
    assert_eq!(
        value["results"][0]["notes"],
        serde_json::json!(NOTES),
        "{value}"
    );

    let output = run_on(&["convert", "--overwrite", "--to", "parquet"], &input);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    for note in NOTES {
        let stderr = stderr_of(&output);
        assert!(stderr.contains(&format!("note: {note}")), "{stderr}");
    }
}

#[test]
fn a_decimal_converted_to_xlsx_is_noted_as_text_only_for_the_time_column() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "dec_time.avro", decimal_and_time_avro());

    for (to, note) in [
        ("xlsx", "Changed column types: opens time-millis -> text"),
        (
            "csv",
            "Changed column types: amount decimal(20, 2) -> text; opens time-millis -> text",
        ),
    ] {
        let output = run_on(&["convert", "--json", "--to", to], &input);
        assert!(output.status.success(), "stderr: {}", stderr_of(&output));
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            value["results"][0]["notes"],
            serde_json::json!([note]),
            "{to}: {value}"
        );
    }
}
