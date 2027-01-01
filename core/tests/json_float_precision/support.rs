use crate::common;
use common::write_file;
use iqleb_core::OutputFormat;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

pub(super) fn to_jsonl_lines(input: &std::path::Path) -> Vec<String> {
    let out = input.with_extension("out.jsonl");
    let options = iqleb_core::ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    iqleb_core::convert(input, &out, &options, |_| {}).expect("conversion should succeed");
    std::fs::read_to_string(&out)
        .expect("read output")
        .lines()
        .map(str::to_string)
        .collect()
}

pub(super) fn jsonl_lines_via_parquet(input: &std::path::Path) -> Vec<String> {
    let parquet = common::convert_to(input, OutputFormat::Parquet);
    to_jsonl_lines(&parquet)
}

pub(super) fn field_values(lines: &[String]) -> Vec<serde_json::Value> {
    lines
        .iter()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["v"].clone())
        .collect()
}

pub(super) fn every_route(input: &std::path::Path) -> Vec<Vec<serde_json::Value>> {
    let direct = if input.extension().is_some_and(|e| e == "json") {
        to_jsonl_lines(input)
    } else {
        jsonl_lines_via_parquet(input)
    };
    vec![
        field_values(&direct),
        field_values(&jsonl_lines_via_parquet(input)),
        field_values(&to_jsonl_lines(&common::convert_to(
            input,
            OutputFormat::Arrow,
        ))),
    ]
}

pub(super) fn parsed_lines(lines: &[String]) -> Vec<serde_json::Value> {
    lines
        .iter()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

pub(super) fn assert_nested_exact(input: &std::path::Path, wanted: &[serde_json::Value]) {
    let direct: Vec<serde_json::Value> = if input.extension().is_some_and(|ext| ext == "json") {
        parsed_lines(&to_jsonl_lines(input))
    } else {
        let json = common::convert_to(input, OutputFormat::Json);
        serde_json::from_str(&std::fs::read_to_string(json).unwrap()).unwrap()
    };
    assert_eq!(direct, wanted);
    assert_eq!(parsed_lines(&jsonl_lines_via_parquet(input)), wanted);
}

pub(super) fn parquet_schema(input: &std::path::Path) -> arrow::datatypes::Schema {
    let parquet = common::convert_to(input, OutputFormat::Parquet);
    ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(parquet).unwrap())
        .unwrap()
        .schema()
        .as_ref()
        .clone()
}

pub(super) fn leaf_types(
    data_type: &arrow::datatypes::DataType,
    out: &mut Vec<arrow::datatypes::DataType>,
) {
    use arrow::datatypes::DataType;
    match data_type {
        DataType::List(field) => leaf_types(field.data_type(), out),
        DataType::Struct(fields) => fields
            .iter()
            .for_each(|field| leaf_types(field.data_type(), out)),
        other => out.push(other.clone()),
    }
}

pub(super) fn assert_leaves(
    input: &std::path::Path,
    column: &str,
    expected: arrow::datatypes::DataType,
) {
    let schema = parquet_schema(input);
    let mut every = Vec::new();
    for field in schema.fields() {
        leaf_types(field.data_type(), &mut every);
    }
    assert!(
        !every.contains(&arrow::datatypes::DataType::UInt64),
        "schema leaked UInt64: {schema:?}"
    );
    let mut leaves = Vec::new();
    leaf_types(
        schema.field_with_name(column).unwrap().data_type(),
        &mut leaves,
    );
    assert!(!leaves.is_empty());
    assert!(
        leaves.iter().all(|leaf| *leaf == expected),
        "column {column} leaves are {leaves:?}, wanted {expected:?}"
    );
}

pub(super) fn lines_input(dir: &std::path::Path, name: &str, lines: &[&str]) -> std::path::PathBuf {
    if name.ends_with(".json") {
        write_file(dir, name, format!("[{}]\n", lines.join(",")))
    } else {
        write_file(dir, name, format!("{}\n", lines.join("\n")))
    }
}

pub(super) const PARALLEL_INPUT: &str = "IQLEB_JSON_FLOAT_PRECISION_INPUT";
