use super::splitter::ArraySplitter;
use super::tree::Json;
use super::*;
use arrow::datatypes::{DataType, Field, Schema};
use std::path::Path;
use std::sync::Arc;

#[test]
fn batch_build_error_preserves_path() {
    let path = Path::new("test.json");
    let schema = Arc::new(Schema::new(vec![
        Field::new("a", DataType::Int64, true),
        Field::new("b", DataType::Int64, true),
    ]));
    let names = vec!["a".to_string()];
    let ui_types = vec![UiType::Integer];
    let records = vec![Record::new()];
    let err = JsonBatcher::new(schema, names, ui_types)
        .build(path, records, |i| Position::Record(i + 1), &unbounded(path))
        .unwrap_err();
    match &err {
        IqlebError::ReadFailed { path: err_path, .. } => {
            assert_eq!(err_path, &path.display().to_string());
            assert!(err.to_string().contains(&path.display().to_string()));
        }
        other => panic!("expected ReadFailed, got {other:?}"),
    }
}

fn scan_wrapper(text: &str, colliding: &str) -> Result<(), IqlebError> {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("wrapper.json");
    std::fs::write(&path, text).expect("write the wrapper");
    let TextInput { reader, trip } = super::super::open_after_bom(&path).expect("open");
    let mut splitter = ArraySplitter::new(reader, path, None, trip);
    splitter.wrapper_keys.seed(colliding);
    splitter.classify_top_level().map(|_| ())
}

#[test]
fn a_digest_collision_between_distinct_wrapper_keys_is_not_a_duplicate() {
    scan_wrapper(r#"{"data":[{"a":1}],"b":2,"c":3}"#, "b").expect("distinct keys are accepted");
}

#[test]
fn a_real_duplicate_behind_a_digest_collision_is_still_refused() {
    let error = scan_wrapper(r#"{"data":[{"a":1}],"b":2,"b":3}"#, "b").unwrap_err();
    assert!(error
        .to_string()
        .contains("duplicate key 'b' in wrapper object"));
}

#[test]
fn a_duplicate_is_refused_before_its_own_value_is_read() {
    let error = scan_wrapper(r#"{"data":[{"a":1}],"b":2,"b":}"#, "x").unwrap_err();
    assert!(error.to_string().contains("duplicate key 'b'"), "{error}");
}

#[test]
fn a_colliding_key_is_judged_by_the_members_read_so_far() {
    let error = scan_wrapper(r#"{"data":[{"a":1}],"c":2,"x":,"c":3}"#, "c").unwrap_err();
    assert!(!error.to_string().contains("duplicate key"), "{error}");
}

fn rewritten_between_passes(path: &Path, changed: &str) -> Result<Vec<RecordBatch>, IqlebError> {
    let reference = std::fs::read_to_string(path).expect("read the reference records");
    let width = reference.len().max(changed.len());
    let pad = |text: &str| format!("{text}{}", " ".repeat(width - text.len()));
    std::fs::write(path, pad(&reference)).expect("pad the reference records");
    let modified = std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .expect("the reference modification time");
    let padded = pad(changed);
    let mut rewrite = |_| {
        std::fs::write(path, &padded).expect("rewrite the records between passes");
        std::fs::File::options()
            .write(true)
            .open(path)
            .and_then(|file| file.set_modified(modified))
            .expect("restore the modification time");
    };
    open(
        path,
        &[],
        SchemaScope::Complete(&mut rewrite),
        &ConversionCancellation::new(),
    )
    .expect("the reference records are discovered")
    .batches
    .collect()
}

fn refusal(reference: &str, changed: &str) -> (&'static str, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("records.json");
    std::fs::write(&path, reference).expect("write the reference records");
    let error =
        rewritten_between_passes(&path, changed).expect_err("the rewritten records are refused");
    (
        error.kind(),
        error
            .to_string()
            .replace(&path.display().to_string(), "records.json"),
    )
}

fn with_mixed_column(reference: &str) -> String {
    reference.replacen('[', r#"[{"mixed":{"k":1}},{"mixed":"s"},"#, 1)
}

fn assert_refused_in_both_modes(
    case: &str,
    reference: &str,
    changed: &str,
    expected: (&str, &str),
) {
    for reference in [reference.to_string(), with_mixed_column(reference)] {
        let (kind, message) = refusal(&reference, changed);
        assert_eq!(
            (kind, message.as_str()),
            expected,
            "{case} after {reference}"
        );
    }
}

const FLAT: &str = r#"[{"a":1,"b":"x","c":true}]"#;
const NESTED: &str = r#"[{"a":1,"n":{"x":1,"y":"s"}}]"#;
const TWO_NESTED: &str = r#"[{"m":{"x":1},"n":{"x":1}}]"#;

const REFUSALS: &[(&str, &str, &str, &str, &str)] = &[
        ("syntax", FLAT, "[\n{\"a\":1,\"b\":\"x\",\"c\":true},\n{\"a\":2,\"b\":tru}\n]", "invalid-data", "'records.json' isn't valid — expected JSON: the JSON is damaged or not valid at line 3, col 15"),
        ("nested syntax", NESTED, r#"[{"a":1,"n":{"x":1,"y":}}]"#, "invalid-data", "'records.json' isn't valid — expected JSON: the JSON is damaged or not valid at line 1, col 24"),
        ("array record", FLAT, r#"[{"a":1},[1,2]]"#, "invalid-data", "'records.json' isn't valid — expected a JSON array of objects: record 2 is an array rather than an object"),
        ("string record", FLAT, r#"[{"a":1},"text"]"#, "invalid-data", "'records.json' isn't valid — expected a JSON array of objects: record 2 is a string rather than an object"),
        ("broken array record", FLAT, r#"[{"a":1},[1,}]"#, "invalid-data", "'records.json' isn't valid — expected JSON: the JSON is damaged or not valid at line 1, col 10"),
        ("repeated key", FLAT, r#"[{"a":1,"b":"x","a":2}]"#, "invalid-data", "'records.json' isn't valid — expected JSON: duplicate key 'a' in record at line 1, col 22"),
        ("repeated nested key", NESTED, r#"[{"a":1,"n":{"x":1,"x":2}}]"#, "invalid-data", "'records.json' isn't valid — expected JSON: duplicate key 'n.x' in record at line 1, col 25"),
        ("malformed repeat", FLAT, r#"[{"a":1,"a":tru}]"#, "invalid-data", "'records.json' isn't valid — expected JSON: the JSON is damaged or not valid at line 1, col 16"),
        ("late key", FLAT, r#"[{"a":1},{"a":2,"z":1,"y":2}]"#, "value-out-of-range", "Column 'z' has a value that doesn't fit: 'z' first appears at record 2, after the columns for this read were fixed — if the file is being written to while Iqleb reads it, convert a copy instead"),
        ("late key then syntax", FLAT, r#"[{"a":1,"z":1,"b":}]"#, "invalid-data", "'records.json' isn't valid — expected JSON: the JSON is damaged or not valid at line 1, col 19"),
        ("late key with repeated inner key", FLAT, r#"[{"a":1,"z":{"q":1,"q":2}}]"#, "invalid-data", "'records.json' isn't valid — expected JSON: duplicate key 'z.q' in record at line 1, col 25"),
        ("repeated late key", FLAT, r#"[{"z":1,"z":2}]"#, "invalid-data", "'records.json' isn't valid — expected JSON: duplicate key 'z' in record at line 1, col 14"),
        ("first wrong type", FLAT, r#"[{"a":1},{"c":"no","a":"x"},{"a":"y"}]"#, "value-out-of-range", "Column 'c' has a value that doesn't fit: expected boolean but found 'no' at record 2"),
        ("float for integer", FLAT, r#"[{"a":1.5}]"#, "value-out-of-range", "Column 'a' has a value that doesn't fit: expected integer but found '1.5' at record 1"),
        ("u64 for integer", FLAT, r#"[{"a":9223372036854775808}]"#, "value-out-of-range", "Column 'a' has a value that doesn't fit: expected integer but found '9223372036854775808' at record 1"),
        ("object for boolean", FLAT, r#"[{"c":{"k":"vvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvv"}}]"#, "value-out-of-range", r#"Column 'c' has a value that doesn't fit: expected boolean but found '{"k":"vvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvv…' at record 1"#),
        ("long string for integer", FLAT, r#"[{"a":"0123456789012345678901234567890123456789012345"}]"#, "value-out-of-range", "Column 'a' has a value that doesn't fit: expected integer but found '0123456789012345678901234567890123456789…' at record 1"),
        ("wide characters for boolean", FLAT, r#"[{"c":"ééééééééééééééééééééééééééééééééééééééééééé"}]"#, "value-out-of-range", "Column 'c' has a value that doesn't fit: expected boolean but found 'éééééééééééééééééééééééééééééééééééééééé…' at record 1"),
        ("wrong type then syntax", FLAT, r#"[{"a":"x"},{"a":1},{"b":}]"#, "invalid-data", "'records.json' isn't valid — expected JSON: the JSON is damaged or not valid at line 1, col 25"),
        ("wrong type then late key", FLAT, r#"[{"a":"x"},{"z":1}]"#, "value-out-of-range", "Column 'z' has a value that doesn't fit: 'z' first appears at record 2, after the columns for this read were fixed — if the file is being written to while Iqleb reads it, convert a copy instead"),
        ("wrong type then non-object", FLAT, r#"[{"a":"x"},5]"#, "invalid-data", "'records.json' isn't valid — expected a JSON array of objects: record 2 is a number rather than an object"),
        ("wrong type then repeated key", FLAT, r#"[{"a":"x"},{"b":"1","b":"2"}]"#, "invalid-data", "'records.json' isn't valid — expected JSON: duplicate key 'b' in record at line 1, col 28"),
        ("wrong type then missing comma", FLAT, r#"[{"a":"x"} {"a":1}]"#, "invalid-data", "'records.json' isn't valid — expected JSON: the JSON is damaged or not valid at line 1, col 12"),
        ("wrong type then unclosed array", FLAT, r#"[{"a":"x"},{"a":1}"#, "invalid-data", "'records.json' isn't valid — expected JSON: the array is not closed before the end of the file"),
        ("wrong type then trailing content", FLAT, r#"[{"a":"x"}] x"#, "invalid-data", "'records.json' isn't valid — expected JSON: the JSON is damaged or not valid at line 1, col 13"),
        ("wrong type then syntax in the record", FLAT, r#"[{"a":"x","b":}]"#, "invalid-data", "'records.json' isn't valid — expected JSON: the JSON is damaged or not valid at line 1, col 15"),
        ("nested late key", NESTED, r#"[{"a":1,"n":{"x":1}},{"a":2,"n":{"x":1,"late":2}}]"#, "value-out-of-range", "Column 'n' has a value that doesn't fit: 'n.late' first appears at record 1, after the columns for this read were fixed — if the file is being written to while Iqleb reads it, convert a copy instead"),
        ("wrong type outranks nested", NESTED, r#"[{"a":1,"n":{"x":1,"late":2}},{"a":"s"}]"#, "value-out-of-range", "Column 'a' has a value that doesn't fit: expected integer but found 's' at record 2"),
        ("nested wrong shape", NESTED, r#"[{"a":1,"n":"text"}]"#, "value-out-of-range", r#"Column 'n' has a value that doesn't fit: Json error: whilst decoding field 'n': expected { got "text""#),
        ("nested wrong field type", NESTED, r#"[{"a":1,"n":{"x":"text"}}]"#, "value-out-of-range", r#"Column 'n' has a value that doesn't fit: Json error: whilst decoding field 'n': whilst decoding field 'x': failed to parse "text" as Int64"#),
        ("nested column order", TWO_NESTED, r#"[{"m":{"x":1},"n":{"x":1,"late":1}},{"m":{"x":1,"late":1},"n":{"x":1}}]"#, "value-out-of-range", "Column 'm' has a value that doesn't fit: 'm.late' first appears at record 1, after the columns for this read were fixed — if the file is being written to while Iqleb reads it, convert a copy instead"),
    ];

#[test]
fn records_refused_after_discovery_keep_their_error() {
    for (case, reference, changed, kind, message) in REFUSALS {
        assert_refused_in_both_modes(case, reference, changed, (*kind, *message));
    }
}

fn records(count: usize, record: impl Fn(usize) -> String) -> String {
    format!(
        "[\n{}\n]",
        (1..=count).map(record).collect::<Vec<_>>().join(",\n")
    )
}

#[test]
fn records_past_the_first_batch_are_numbered_from_the_start_of_the_file() {
    let flat = |i: usize| format!(r#"{{"a":{i}}}"#);
    let nested = |i: usize| format!(r#"{{"a":{i},"n":{{"x":1}}}}"#);
    let cases = [
        (
            "second batch wrong type",
            FLAT,
            records(BATCH_SIZE + 3, |i| match i {
                _ if i == BATCH_SIZE + 2 => r#"{"a":"x"}"#.to_string(),
                _ => flat(i),
            }),
            (
                "value-out-of-range",
                format!(
                    "Column 'a' has a value that doesn't fit: expected integer but found 'x' \
                         at record {}",
                    BATCH_SIZE + 2
                ),
            ),
        ),
        (
            "second batch nested late key",
            NESTED,
            records(BATCH_SIZE + 3, |i| match i {
                _ if i == BATCH_SIZE + 3 => r#"{"a":1,"n":{"x":1,"late":2}}"#.to_string(),
                _ => nested(i),
            }),
            (
                "value-out-of-range",
                format!(
                    "Column 'n' has a value that doesn't fit: 'n.late' first appears at \
                         record {}, after the columns for this read were fixed — if the file is \
                         being written to while Iqleb reads it, convert a copy instead",
                    BATCH_SIZE + 1
                ),
            ),
        ),
        (
            "earlier batch wrong type",
            FLAT,
            records(BATCH_SIZE + 8, |i| match i {
                5 => r#"{"a":"x"}"#.to_string(),
                _ if i == BATCH_SIZE + 8 => r#"{"b":}"#.to_string(),
                _ => flat(i),
            }),
            (
                "value-out-of-range",
                "Column 'a' has a value that doesn't fit: expected integer but found 'x' at \
                     record 5"
                    .to_string(),
            ),
        ),
        (
            "second batch syntax",
            FLAT,
            records(BATCH_SIZE + 3, |i| match i {
                _ if i == BATCH_SIZE + 2 => r#"{"b":}"#.to_string(),
                _ => flat(i),
            }),
            (
                "invalid-data",
                format!(
                    "'records.json' isn't valid — expected JSON: the JSON is damaged or not valid at line {}, \
                         col 6",
                    BATCH_SIZE + 3
                ),
            ),
        ),
    ];
    for (case, reference, changed, (kind, message)) in cases {
        assert_refused_in_both_modes(case, reference, &changed, (kind, &message));
    }
}

#[test]
fn decoded_values_match_the_record_map_build_in_both_modes() {
    let reference = r#"[{"i":1,"f":1.5,"b":true,"s":"x","n":{"k":1,"l":[1]},"e\"scé":1}]"#;
    let changed = r#"[
{"i":0,"f":3,"b":false,"s":"a\"b\\cé\n","n":{"k":null,"l":[]},"e\"scé":2},
{"i":-9223372036854775808,"f":9223372036854775808,"s":12,"n":null},
{"i":9223372036854775807,"f":-0.0,"b":null,"s":2.5,"n":{"l":[1,null]}},
{"f":1e300,"s":{"k":[1,null]}},
{"s":[1,"x"],"i":null},
{"s":true,"f":0.1},
{}
]"#;
    let Json::Array(items) = parse_json(changed) else {
        panic!("the changed records are an array");
    };
    let parsed: Vec<Record> = items
        .into_iter()
        .map(|item| match item {
            Json::Object(record) => record,
            other => panic!("{other:?} is not a record"),
        })
        .collect();
    for (reference, stringified) in [
        (reference.to_string(), false),
        (with_mixed_column(reference), true),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("records.json");
        std::fs::write(&path, &reference).expect("write the reference records");
        let budget = guard::Budget::new(&path, u64::MAX);
        let cols = discover(
            &path,
            None,
            &mut |_| {},
            &ConversionCancellation::new(),
            &budget,
        )
        .expect("discover the reference records");
        let ui_types = cols.ui_types_forcing(&[]);
        assert_eq!(
            cols.needs_value_stringify(&ui_types),
            stringified,
            "{reference}"
        );
        let expected = JsonBatcher::new(cols.schema_with(&ui_types), cols.names.clone(), ui_types)
            .build(
                &path,
                parsed.clone(),
                |i| Position::Record(i + 1),
                &unbounded(&path),
            )
            .expect("the record map build succeeds");

        let decoded = rewritten_between_passes(&path, changed).expect("the records decode");

        assert_eq!(decoded, vec![expected], "{reference}");
        let text = decoded[0]
            .column_by_name("s")
            .expect("s column")
            .as_any()
            .downcast_ref::<arrow::array::StringArray>()
            .expect("s is text")
            .iter()
            .collect::<Vec<_>>();
        assert_eq!(
            text,
            vec![
                Some("a\"b\\c\u{e9}\n"),
                Some("12"),
                Some("2.5"),
                Some(r#"{"k":[1,null]}"#),
                Some(r#"[1,"x"]"#),
                Some("true"),
                None,
            ],
            "{reference}"
        );
    }
}

fn unbounded(path: &std::path::Path) -> super::NestedLedger {
    super::NestedLedger::new(crate::read::guard::Budget::new(path, u64::MAX))
}
