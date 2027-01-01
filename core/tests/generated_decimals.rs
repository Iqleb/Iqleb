//! Bridge tests verifying exact decimal representation across conversion.

use arrow::array::builder::{
    Decimal128Builder, Decimal256Builder, ListBuilder, MapBuilder, StringBuilder,
};
use arrow::array::{ArrayRef, Decimal128Array, Decimal256Array, RecordBatch, StructArray};
use arrow::datatypes::{i256, DataType, Field, Schema};
use arrow::ipc::writer::FileWriter;
use iqleb_core::OutputFormat;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::common;
use common::{convert_to, inspect};

const DECIMAL_COLUMNS: [&str; 4] = ["amount", "unit_price", "tax_rate", "adjustment"];

fn corpus_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/test_datasets/sample")
}

fn staged(dir: &Path) -> PathBuf {
    let source = corpus_root().join("parquet/financials_sample.parquet");
    let work = dir.join("financials_sample.parquet");
    fs::copy(&source, &work).unwrap_or_else(|e| panic!("copy {}: {e}", source.display()));
    work
}

fn expected_cells() -> Vec<(String, Vec<Option<String>>)> {
    let path = corpus_root().join("jsonl/financials_sample.jsonl");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let rows: Vec<Value> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("corpus JSONL must be valid JSON"))
        .collect();
    assert!(!rows.is_empty(), "the corpus JSONL must hold rows");

    DECIMAL_COLUMNS
        .iter()
        .map(|name| {
            let cells = rows
                .iter()
                .map(|row| {
                    let value = row
                        .get(name)
                        .unwrap_or_else(|| panic!("{name} missing from a corpus JSONL row"));
                    match value {
                        Value::Null => None,
                        Value::String(s) => Some(s.clone()),
                        other => panic!("{name}: expected an exact decimal string, got {other}"),
                    }
                })
                .collect();
            (name.to_string(), cells)
        })
        .collect()
}

fn produced_cells(jsonl: &Path, column: &str) -> Vec<Option<String>> {
    let text =
        fs::read_to_string(jsonl).unwrap_or_else(|e| panic!("read {}: {e}", jsonl.display()));
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let row: Value = serde_json::from_str(line).expect("engine output must be valid JSON");
            match row.get(column) {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s.clone()),
                Some(other) => Some(other.to_string()),
            }
        })
        .collect()
}

#[test]
fn the_corpus_parquet_declares_decimal_columns() {
    let source = corpus_root().join("parquet/financials_sample.parquet");
    assert!(
        source.is_file(),
        "the committed corpus must carry {} — run `mockdata samples`",
        source.display()
    );
    let info = inspect(&source);
    for name in DECIMAL_COLUMNS {
        let column = info
            .columns
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("{name} missing from the corpus parquet"));
        assert_eq!(
            column.ui_type.to_string(),
            "string",
            "{name}: a decimal column must reach the taxonomy as text, not as a float"
        );
    }
}

#[test]
fn decimal_values_survive_parquet_to_text_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let work = staged(dir.path());

    let produced = convert_to(&work, OutputFormat::Jsonl);

    for (column, expected) in expected_cells() {
        let actual = produced_cells(&produced, &column);
        assert_eq!(
            actual, expected,
            "{column}: parquet -> jsonl changed the decimal values"
        );
        assert!(
            expected.iter().any(Option::is_some),
            "{column}: the fixture must carry at least one non-null value"
        );
        if column == "adjustment" {
            let nulls = expected.iter().filter(|cell| cell.is_none()).count();
            let negatives = expected.iter().flatten().filter(|s| s.starts_with('-'));
            assert_eq!((nulls, negatives.count(), expected.len()), (2, 3, 10));
        }
    }
}

#[test]
fn decimal_values_survive_parquet_to_csv_and_tsv_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let work = staged(dir.path());

    for (format, delimiter) in [(OutputFormat::Csv, ','), (OutputFormat::Tsv, '\t')] {
        let produced = convert_to(&work, format);
        let text = fs::read_to_string(&produced).expect("read the produced text");
        let mut rows = text
            .lines()
            .map(|line| line.split(delimiter).map(|cell| cell.trim_matches('"')));
        let header: Vec<&str> = rows.next().expect("header").collect();
        let rows: Vec<Vec<&str>> = rows.map(Iterator::collect).collect();
        assert_eq!(rows.len(), 10, "the sample corpus is ten rows");

        for (column, expected) in expected_cells() {
            let at = header
                .iter()
                .position(|name| *name == column)
                .unwrap_or_else(|| panic!("{column} missing from the {format:?} header"));
            let actual: Vec<Option<String>> = rows
                .iter()
                .map(|row| (!row[at].is_empty()).then(|| row[at].to_string()))
                .collect();
            assert_eq!(
                actual, expected,
                "{column}: parquet -> {format:?} changed the decimal values"
            );
        }
    }
}

#[test]
fn the_corpus_parquet_physical_encodings_match_spec() {
    use arrow::datatypes::DataType;
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
    use parquet::basic::{DecimalType, LogicalType, Type as PhysicalType};

    let source = corpus_root().join("parquet/financials_sample.parquet");
    let file = fs::File::open(&source).expect("open corpus parquet");
    let builder = ParquetRecordBatchReaderBuilder::try_new(file).expect("read parquet metadata");
    let arrow_schema = builder.schema();
    let metadata = builder.metadata();
    let schema_descr = metadata.file_metadata().schema_descr();

    let expected_specs: [(&str, PhysicalType, i32, i32, i32); 4] = [
        ("tax_rate", PhysicalType::INT32, 0, 5, 4),
        ("amount", PhysicalType::INT64, 0, 18, 2),
        ("adjustment", PhysicalType::INT64, 0, 18, 2),
        ("unit_price", PhysicalType::FIXED_LEN_BYTE_ARRAY, 16, 38, 6),
    ];

    for (name, physical, len, precision, scale) in expected_specs {
        let col = schema_descr
            .columns()
            .iter()
            .find(|c| c.name() == name)
            .unwrap_or_else(|| panic!("{name} missing in parquet column descriptors"));
        assert_eq!(
            col.physical_type(),
            physical,
            "{name} physical type mismatch"
        );
        if len > 0 {
            assert_eq!(col.type_length(), len, "{name} type length mismatch");
        }
        assert_eq!(
            col.logical_type_ref(),
            Some(&LogicalType::Decimal(DecimalType { scale, precision })),
            "{name} logical decimal mismatch"
        );

        let arrow_field = arrow_schema
            .field_with_name(name)
            .unwrap_or_else(|_| panic!("{name} missing in arrow schema"));
        assert_eq!(
            *arrow_field.data_type(),
            DataType::Decimal128(precision as u8, scale as i8),
            "{name} arrow datatype mismatch"
        );
    }
}

#[test]
fn decimal_values_survive_parquet_to_json_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let work = staged(dir.path());

    let produced = convert_to(&work, OutputFormat::Json);
    let text = fs::read_to_string(&produced).expect("read produced json");
    let rows: Vec<Value> = serde_json::from_str(&text).expect("valid json array");
    assert_eq!(rows.len(), 10, "the sample corpus is ten rows");

    for (column, expected) in expected_cells() {
        let actual: Vec<Option<String>> = rows
            .iter()
            .map(|row| match row.get(&column) {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s.clone()),
                Some(other) => Some(other.to_string()),
            })
            .collect();
        assert_eq!(actual, expected, "{column}: parquet -> json changed values");
    }
}

#[test]
fn decimal_values_survive_parquet_to_arrow_ipc_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let work = staged(dir.path());

    let arrow_file = convert_to(&work, OutputFormat::Arrow);
    let info = inspect(&arrow_file);
    for name in DECIMAL_COLUMNS {
        let col = info
            .columns
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("{name} missing in arrow inspection"));
        assert_eq!(col.ui_type.to_string(), "string");
    }

    let jsonl = convert_to(&arrow_file, OutputFormat::Jsonl);
    for (column, expected) in expected_cells() {
        let actual = produced_cells(&jsonl, &column);
        assert_eq!(
            actual, expected,
            "{column}: parquet -> arrow -> jsonl changed decimal values"
        );
    }
}

const NEGATIVE_SCALE_UNSCALED: [Option<i128>; 8] = [
    Some(0),
    Some(1),
    Some(-1),
    Some(12),
    Some(99_999),
    Some(9_999_999_999),
    Some(-9_999_999_999),
    None,
];

fn negative_scale_text(unscaled: i128, scale: i8) -> String {
    let zeros = "0".repeat(usize::from(scale.unsigned_abs()));
    if unscaled == 0 {
        "0".to_string()
    } else {
        format!("{unscaled}{zeros}")
    }
}

fn negative_scale_columns(scales: &[i8]) -> (RecordBatch, Vec<(String, i8)>) {
    let mut fields = Vec::new();
    let mut arrays: Vec<ArrayRef> = Vec::new();
    let mut named = Vec::new();
    for &scale in scales {
        let name128 = format!("d128_{}", scale.unsigned_abs());
        let type128 = DataType::Decimal128(10, scale);
        fields.push(Field::new(&name128, type128.clone(), true));
        arrays.push(Arc::new(
            Decimal128Array::from(NEGATIVE_SCALE_UNSCALED.to_vec()).with_data_type(type128),
        ));
        named.push((name128, scale));
        let name256 = format!("d256_{}", scale.unsigned_abs());
        let type256 = DataType::Decimal256(20, scale);
        fields.push(Field::new(&name256, type256.clone(), true));
        arrays.push(Arc::new(
            Decimal256Array::from(
                NEGATIVE_SCALE_UNSCALED
                    .iter()
                    .map(|v| v.map(i256::from_i128))
                    .collect::<Vec<_>>(),
            )
            .with_data_type(type256),
        ));
        named.push((name256, scale));
    }
    let batch = RecordBatch::try_new(Arc::new(Schema::new(fields)), arrays).unwrap();
    (batch, named)
}

fn negative_scale_source(dir: &Path, scales: &[i8]) -> (PathBuf, Vec<(String, i8)>) {
    let (batch, named) = negative_scale_columns(scales);
    let path = dir.join("negative_scale.arrow");
    let mut writer =
        FileWriter::try_new(fs::File::create(&path).unwrap(), &batch.schema()).unwrap();
    writer.write(&batch).unwrap();
    writer.finish().unwrap();
    (path, named)
}

fn expected_negative_scale(scale: i8) -> Vec<Option<String>> {
    NEGATIVE_SCALE_UNSCALED
        .iter()
        .map(|v| v.map(|v| negative_scale_text(v, scale)))
        .collect()
}

#[test]
fn negative_scale_decimals_write_the_exact_integer_in_jsonl() {
    let dir = tempfile::tempdir().unwrap();
    let (source, named) = negative_scale_source(dir.path(), &[-1, -2, -10]);
    let produced = convert_to(&source, OutputFormat::Jsonl);
    for (column, scale) in named {
        assert_eq!(
            produced_cells(&produced, &column),
            expected_negative_scale(scale),
            "{column}: scale {scale}"
        );
    }
}

#[test]
fn negative_scale_decimals_write_the_exact_integer_in_csv() {
    let dir = tempfile::tempdir().unwrap();
    let (source, named) = negative_scale_source(dir.path(), &[-1, -2, -10]);
    let produced = convert_to(&source, OutputFormat::Csv);
    let text = fs::read_to_string(&produced).unwrap();
    let mut lines = text.lines();
    let headers: Vec<&str> = lines.next().unwrap().split(',').collect();
    let rows: Vec<Vec<&str>> = lines.map(|line| line.split(',').collect()).collect();
    for (column, scale) in named {
        let index = headers.iter().position(|h| *h == column).unwrap();
        let cells: Vec<Option<String>> = rows
            .iter()
            .map(|row| Some(row[index].to_string()).filter(|c| !c.is_empty()))
            .collect();
        assert_eq!(
            cells,
            expected_negative_scale(scale),
            "{column}: scale {scale}"
        );
    }
}

#[test]
fn negative_scale_decimals_report_the_exact_integer_as_inspect_extremes() {
    let dir = tempfile::tempdir().unwrap();
    let (source, named) = negative_scale_source(dir.path(), &[-1, -2, -10]);
    let info = inspect(&source);
    for (column, scale) in named {
        let stats = &info
            .columns
            .iter()
            .find(|c| c.name == column)
            .unwrap()
            .stats;
        assert_eq!(
            stats.min.as_deref(),
            Some(negative_scale_text(-9_999_999_999, scale).as_str()),
            "{column}: min"
        );
        assert_eq!(
            stats.max.as_deref(),
            Some(negative_scale_text(9_999_999_999, scale).as_str()),
            "{column}: max"
        );
    }
}

#[test]
fn a_zero_only_negative_scale_decimal_column_reports_zero_as_both_extremes() {
    let dir = tempfile::tempdir().unwrap();
    let schema = Arc::new(Schema::new(vec![Field::new(
        "zero",
        DataType::Decimal128(8, -2),
        true,
    )]));
    let column: ArrayRef = Arc::new(
        Decimal128Array::from(vec![Some(0), Some(0)]).with_data_type(DataType::Decimal128(8, -2)),
    );
    let batch = RecordBatch::try_new(schema, vec![column]).unwrap();
    let path = dir.path().join("zero.arrow");
    let mut writer =
        FileWriter::try_new(fs::File::create(&path).unwrap(), &batch.schema()).unwrap();
    writer.write(&batch).unwrap();
    writer.finish().unwrap();
    let stats = &inspect(&path).columns[0].stats;
    assert_eq!(stats.min.as_deref(), Some("0"));
    assert_eq!(stats.max.as_deref(), Some("0"));
}

#[test]
fn negative_scale_decimals_inside_nested_values_write_the_exact_integer() {
    let dir = tempfile::tempdir().unwrap();
    let narrow = DataType::Decimal128(8, -2);
    let wide = DataType::Decimal256(20, -2);

    let mut list = ListBuilder::new(Decimal128Builder::new().with_data_type(narrow.clone()));
    list.values().append_value(0);
    list.values().append_value(12);
    list.append(true);
    list.values().append_value(-12);
    list.append(true);

    let mut wide_list = ListBuilder::new(Decimal256Builder::new().with_data_type(wide.clone()));
    wide_list.values().append_value(i256::ZERO);
    wide_list.append(true);
    wide_list.values().append_value(i256::from_i128(-12));
    wide_list.append(true);

    let mut map = MapBuilder::new(
        None,
        StringBuilder::new(),
        Decimal128Builder::new().with_data_type(narrow.clone()),
    );
    map.keys().append_value("k");
    map.values().append_value(0);
    map.append(true).unwrap();
    map.keys().append_value("k");
    map.values().append_value(12);
    map.append(true).unwrap();

    let field = Arc::new(Field::new("x", narrow.clone(), true));
    let structs = StructArray::from(vec![(
        field,
        Arc::new(Decimal128Array::from(vec![0, -12]).with_data_type(narrow)) as ArrayRef,
    )]);

    let columns: Vec<(&str, ArrayRef)> = vec![
        ("list", Arc::new(list.finish())),
        ("wide_list", Arc::new(wide_list.finish())),
        ("map", Arc::new(map.finish())),
        ("struct", Arc::new(structs)),
    ];
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    let path = dir.path().join("nested_negative_scale.arrow");
    let mut writer =
        FileWriter::try_new(fs::File::create(&path).unwrap(), &batch.schema()).unwrap();
    writer.write(&batch).unwrap();
    writer.finish().unwrap();

    let produced = convert_to(&path, OutputFormat::Jsonl);
    let cells = |column: &str| -> Vec<String> {
        produced_cells(&produced, column)
            .into_iter()
            .map(Option::unwrap)
            .collect()
    };
    assert_eq!(cells("list"), ["[0,1200]", "[-1200]"]);
    assert_eq!(cells("wide_list"), ["[0]", "[-1200]"]);
    assert_eq!(cells("map"), [r#"{"k":0}"#, r#"{"k":1200}"#]);
    assert_eq!(cells("struct"), [r#"{"x":0}"#, r#"{"x":-1200}"#]);
}
