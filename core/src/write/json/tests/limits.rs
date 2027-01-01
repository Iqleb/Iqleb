use super::super::cells::{Cells, Objects};
use super::super::rows::write_record;
use super::*;

fn encode(value: &Value, limit: usize) -> Result<Vec<u8>, IqlebError> {
    let mut bytes = Vec::new();
    let written = write_record(value, limit, 7, Path::new("out.json"), &mut bytes);
    assert!(bytes.len() <= limit);
    written.map(|()| bytes)
}

#[test]
fn a_record_of_exactly_the_limit_is_kept_and_one_byte_more_is_refused() {
    let value = json!({"key": "\"\"\u{1}"});
    let text = br#"{"key":"\"\"\u0001"}"#;
    assert_eq!(encode(&value, text.len()).unwrap(), text);
    assert!(matches!(
        encode(&value, text.len() - 1),
        Err(IqlebError::JsonRecordLimit { row: 7, size }) if size == text.len() as u64
    ));
}

#[test]
fn an_oversize_record_reports_its_full_size_while_holding_only_the_limit() {
    let value = json!({"s": "x".repeat(1000)});
    assert!(matches!(
        encode(&value, 16),
        Err(IqlebError::JsonRecordLimit { row: 7, size: 1008 })
    ));
}

#[test]
fn a_large_record_is_kept_or_refused_with_its_row_and_size_for_any_job_count() {
    let frame = r#"{"s":""}"#.len();
    let texts = |text: String| {
        batch(vec![(
            "s",
            Arc::new(StringArray::from(vec![
                "a".to_string(),
                text,
                "c".to_string(),
            ])) as ArrayRef,
        )])
    };
    let fits = texts("x".repeat(MAX_JSON_RECORD_BYTES - frame));
    assert_same(&[fits]);
    let escaped = texts("\u{1}".repeat(MAX_JSON_RECORD_BYTES / 6));
    for jobs in [0, 2] {
        let small = batch(vec![("s", Arc::new(StringArray::from(vec!["z"; 5])))]);
        let (before, error) = written(&[small, escaped.clone()], &LINES, jobs);
        assert_eq!(
            before,
            [b"{\"s\":\"z\"}\n".repeat(5), b"{\"s\":\"a\"}\n".to_vec()].concat()
        );
        let size = (MAX_JSON_RECORD_BYTES / 6 * 6 + frame) as u64;
        assert!(matches!(
            error,
            Some(IqlebError::JsonRecordLimit { row: 7, size: found }) if found == size
        ));
    }
}

#[test]
fn a_batch_of_unrelated_long_values_is_written_without_the_record_map() {
    let long = "y".repeat(1 << 20);
    let texts = StringArray::from(vec![long.as_str(), "b", "c", "d", "e"]);
    let item = Arc::new(Field::new("item", DataType::Utf8, true));
    let offsets = OffsetBuffer::new(vec![0, 1, 5].into());
    let lists = ListArray::new(item, offsets, Arc::new(texts), None);
    let batch = batch(vec![("l", Arc::new(lists))]);
    let objects = Objects::of_batch(&batch, Path::new("in")).unwrap();
    assert!(objects.largest(0..batch.num_rows()) > MAX_JSON_RECORD_BYTES);
    assert!(objects.at_most(0) <= MAX_JSON_RECORD_BYTES);
    assert_same(std::slice::from_ref(&batch));
}

fn assert_bounded(array: ArrayRef) {
    let batch = batch(vec![("a", array.clone()), ("b", array)]);
    let objects = Objects::of_batch(&batch, Path::new("in")).unwrap();
    for row in 0..batch.num_rows() {
        let mut bytes = Vec::new();
        objects.write(row, &mut bytes).unwrap();
        assert!(bytes.len() <= objects.at_most(row), "row {row}");
        assert!(
            objects.at_most(row) <= objects.largest(0..batch.num_rows()),
            "row {row}"
        );
    }
}

#[test]
fn the_size_bounds_cover_every_value() {
    let bytes = [vec![1u8; 100], vec![], vec![2u8; 1]];
    let texts = StringArray::from(vec!["\u{1}".repeat(90), String::new(), "a".into()]);
    let numbers = [Some(vec![Some(i32::MIN); 40]), None, Some(vec![])];
    assert_bounded(Arc::new(Int64Array::from(vec![i64::MIN, 0])));
    assert_bounded(Arc::new(Float64Array::from(vec![
        f64::MIN,
        -f64::MIN_POSITIVE,
        f64::NAN,
    ])));
    assert_bounded(Arc::new(TimestampMicrosecondArray::from(vec![
        1_700_000_000_123_456,
    ])));
    assert_bounded(Arc::new(BinaryArray::from_iter_values(bytes)));
    assert_bounded(Arc::new(super::cells::map(
        Arc::new(texts.clone()),
        vec![0, 2, 3],
    )));
    assert_bounded(Arc::new(texts));
    assert_bounded(Arc::new(ListArray::from_iter_primitive::<Int32Type, _, _>(
        numbers.clone(),
    )));
    let fixed = [Some(vec![Some(i32::MIN); 9]), None];
    assert_bounded(Arc::new(FixedSizeListArray::from_iter_primitive::<
        Int32Type,
        _,
        _,
    >(fixed, 9)));
    assert_bounded(Arc::new(super::cells::pair("x", "\u{1}\u{2}")));
}
