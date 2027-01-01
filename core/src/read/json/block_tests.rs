use std::path::PathBuf;

use super::*;

const RECORDS: usize = 60_000;

fn written(dir: &tempfile::TempDir, record: impl Fn(usize) -> String) -> PathBuf {
    let records: Vec<String> = (1..=RECORDS).map(record).collect();
    let path = dir.path().join("t.json");
    std::fs::write(&path, format!("[\n{}\n]", records.join(",\n"))).unwrap();
    path
}

fn schema_of(cols: Option<JsonColumns>) -> Option<(SchemaRef, u64)> {
    cols.map(|cols| (cols.schema_with(&cols.ui_types_forcing(&[])), cols.rows))
}

fn in_blocks(path: &Path) -> Option<(SchemaRef, u64)> {
    let cancellation = ConversionCancellation::default();
    let budget = Budget::for_conversion(path);
    schema_of(discover_blocks(path, 4, &None, &mut |_| {}, &cancellation, &budget).unwrap())
}

fn one_by_one(path: &Path) -> Result<Option<(SchemaRef, u64)>, IqlebError> {
    let cancellation = ConversionCancellation::default();
    let budget = Budget::for_conversion(path);
    discover(path, None, &mut |_| {}, &cancellation, &budget).map(|cols| schema_of(Some(cols)))
}

fn opened(path: &Path) -> Result<BatchSource, IqlebError> {
    open(
        path,
        &[],
        SchemaScope::Complete(&mut |_| {}),
        &ConversionCancellation::default(),
    )
}

#[test]
fn blocks_find_the_schema_the_single_pass_finds() {
    let dir = tempfile::tempdir().unwrap();
    let path = written(&dir, |n| match n {
        59_999 => r#"{"id":1.5,"late":{"x":[1]}}"#.to_owned(),
        n if n % 5_000 == 0 => r#"{"id":1e400}"#.to_owned(),
        n => format!(r#"{{"id":{n},"name":"row {n} \n","tag":null}}"#),
    });
    let blocks = in_blocks(&path);
    assert_eq!(blocks, one_by_one(&path).unwrap());
    assert_eq!(blocks.unwrap().1, RECORDS as u64);
}

#[test]
fn every_value_arrives_in_order_across_blocks() {
    use arrow::array::AsArray;
    let dir = tempfile::tempdir().unwrap();
    let path = written(&dir, |n| {
        format!(
            r#"{{"id":{n},"text":"é{n}\t","half":{n}.5,"even":{}}}"#,
            n % 2 == 0
        )
    });
    let mut next = 1;
    for batch in opened(&path).unwrap().batches {
        let batch = batch.unwrap();
        let ids = batch
            .column(0)
            .as_primitive::<arrow::datatypes::Int64Type>();
        let texts = batch.column(1).as_string::<i32>();
        let halves = batch
            .column(2)
            .as_primitive::<arrow::datatypes::Float64Type>();
        let evens = batch.column(3).as_boolean();
        for row in 0..batch.num_rows() {
            assert_eq!(ids.value(row), next);
            assert_eq!(texts.value(row), format!("é{next}\t"));
            assert_eq!(halves.value(row), next as f64 + 0.5);
            assert_eq!(evens.value(row), next % 2 == 0);
            next += 1;
        }
    }
    assert_eq!(next, RECORDS as i64 + 1);
}

#[test]
fn a_damaged_record_is_refused_with_the_position_of_the_single_pass() {
    let dir = tempfile::tempdir().unwrap();
    for damaged in [
        r#"{"id":01}"#,
        r#"{"id":1,"id":2}"#,
        r#"{"id":"\ud800"}"#,
        "7",
        r#"{"id":1}}"#,
    ] {
        let path = written(&dir, |n| match n {
            50_000 => damaged.to_owned(),
            n => format!(r#"{{"id":{n},"name":"a name to fill the blocks"}}"#),
        });
        assert!(in_blocks(&path).is_none(), "{damaged}");
        let single = one_by_one(&path).unwrap_err().to_string();
        let refused = opened(&path).err().expect("refused").to_string();
        assert_eq!(refused, single, "{damaged}");
    }
}

#[test]
fn a_record_changed_after_the_schema_pass_is_refused_by_its_own_number() {
    let dir = tempfile::tempdir().unwrap();
    let path = written(&dir, |n| match n {
        40_000 => r#"{"id":"text"}"#.to_owned(),
        n => format!(r#"{{"id":{n}}}"#),
    });
    let schema: SchemaRef = std::sync::Arc::new(arrow::datatypes::Schema::new(vec![
        arrow::datatypes::Field::new("id", arrow::datatypes::DataType::Int64, true),
    ]));
    let bounded = schema.clone();
    let budget = Budget::for_conversion(&path);
    let input = open_after_bom(&path).unwrap();
    let results: Vec<_> = elements::stream(
        &path,
        FlatSchema::new(&schema).unwrap(),
        move || {
            (
                JsonBatcher::new(bounded.clone(), vec!["id".into()], vec![UiType::Integer]),
                NestedLedger::new(budget.clone()),
            )
        },
        ArraySplitter::new(input.reader, path.clone(), None, input.trip),
    )
    .collect();
    let (last, whole) = results.split_last().unwrap();
    let error = last.as_ref().unwrap_err().to_string();
    assert!(error.contains("record 40000"), "{error}");
    assert_eq!(whole.len(), 39_999 / BATCH_SIZE);
    assert!(whole.iter().all(Result::is_ok));
}

fn as_array(path: &Path) -> Option<(SchemaRef, u64)> {
    let cancellation = ConversionCancellation::default();
    let found = ArrayBlocks::discover(path, 4, &mut |_| {}, &cancellation).unwrap();
    schema_of(found.map(|found| found.columns))
}

fn rows_of(path: &Path) -> Vec<RecordBatch> {
    let source = opened(path).unwrap();
    let schema = source.schema.clone();
    let batches: Vec<RecordBatch> = source.batches.map(Result::unwrap).collect();
    let (_, whole) = batches.split_last().unwrap();
    assert!(whole.iter().all(|batch| batch.num_rows() == BATCH_SIZE));
    vec![arrow::compute::concat_batches(&schema, &batches).unwrap()]
}

#[test]
fn a_plain_array_is_split_without_framing_its_elements() {
    let dir = tempfile::tempdir().unwrap();
    let record = |n: usize| format!(r#"{{"id":{n},"name":"a name to fill the blocks"}}"#);
    let path = written(&dir, record);
    let lines = std::fs::read_to_string(&path).unwrap();
    let expected = one_by_one(&path).unwrap();
    let values = rows_of(&path);
    assert_eq!(values[0].num_rows(), RECORDS);
    for text in [
        lines.clone(),
        lines.replace('\n', "\r\n"),
        lines.replace('\n', ""),
        lines
            .replace("{", "{\n  ")
            .replace(",\"name\"", ",\n  \"name\""),
        format!("\u{feff} {lines} \n"),
    ] {
        std::fs::write(&path, &text).unwrap();
        assert_eq!(as_array(&path), expected);
        assert_eq!(rows_of(&path), values);
    }
}

#[test]
fn an_array_the_blocks_cannot_split_is_read_by_the_framed_paths() {
    let dir = tempfile::tempdir().unwrap();
    let path = written(&dir, |n| match n % 2 {
        0 => format!(
            r#"{{"id":{n},"text":"}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{}},{{"}}"#
        ),
        _ => format!(r#"{{"id":{n},"text":"plain"}}"#),
    });
    let values = rows_of(&path);
    assert!(as_array(&path).is_some());
    let text = std::fs::read_to_string(&path).unwrap().replace('\n', "");
    std::fs::write(&path, text).unwrap();
    assert!(as_array(&path).is_none());
    assert_eq!(rows_of(&path), values);
    let nested = written(&dir, |n| format!(r#"{{"id":{n},"list":[{n}]}}"#));
    assert!(as_array(&nested).is_none());
    assert_eq!(rows_of(&nested)[0].num_rows(), RECORDS);
}

#[test]
fn an_array_that_is_not_closed_once_is_refused_as_the_single_pass_refuses_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = written(&dir, |n| format!(r#"{{"id":{n},"name":"a name to fill"}}"#));
    let text = std::fs::read_to_string(&path).unwrap();
    let unclosed = text.strip_suffix("\n]").unwrap();
    for damaged in [
        unclosed.to_owned(),
        format!("{unclosed},"),
        format!("{unclosed},\n]"),
        format!("{text}]"),
        format!("{text}{text}"),
        text.replacen("},\n", "}],\n", 1),
        text.replacen("},\n", "},,\n", 1),
    ] {
        std::fs::write(&path, &damaged).unwrap();
        assert_eq!(as_array(&path), None);
        let single = one_by_one(&path).map(|_| ()).unwrap_err().to_string();
        assert_eq!(opened(&path).err().unwrap().to_string(), single);
    }
}
