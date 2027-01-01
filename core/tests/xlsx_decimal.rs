use crate::common::ipc_file::ipc_file;
use crate::common::options::options_for;
use crate::common::packages::zip_part as package_part;
use crate::common::parquet_footer::parquet_bytes;
use arrow::array::{ArrayRef, Decimal128Array, Decimal256Array, RecordBatch, StringArray};
use arrow::datatypes::{i256, DataType, Field, Schema};
use iqleb_core::{convert, verify_output, OutputFormat};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const PRICES: [Option<i128>; 3] = [Some(1999), Some(500), Some(123_450)];

fn decimal_array(data_type: &DataType, values: &[Option<i128>]) -> ArrayRef {
    match data_type {
        DataType::Decimal128(precision, scale) => Arc::new(
            Decimal128Array::from(values.to_vec())
                .with_precision_and_scale(*precision, *scale)
                .expect("valid decimal128"),
        ),
        DataType::Decimal256(precision, scale) => Arc::new(
            Decimal256Array::from(
                values
                    .iter()
                    .map(|value| value.map(i256::from_i128))
                    .collect::<Vec<_>>(),
            )
            .with_precision_and_scale(*precision, *scale)
            .expect("valid decimal256"),
        ),
        other => panic!("not a decimal type: {other}"),
    }
}

fn batch_of(data_type: &DataType, values: &[Option<i128>]) -> RecordBatch {
    let schema = Arc::new(Schema::new(vec![
        Field::new("item", DataType::Utf8, true),
        Field::new("price", data_type.clone(), true),
    ]));
    let items = StringArray::from(vec!["a", "b", "c", "d"][..values.len()].to_vec());
    RecordBatch::try_new(
        schema,
        vec![Arc::new(items), decimal_array(data_type, values)],
    )
    .expect("decimal batch")
}

fn write_fixture(dir: &Path, extension: &str, batch: &RecordBatch) -> PathBuf {
    let path = dir.join(format!("prices.{extension}"));
    let bytes = match extension {
        "parquet" => parquet_bytes(batch, None),
        "arrow" => ipc_file(batch),
        other => panic!("unknown fixture format {other}"),
    };
    std::fs::write(&path, bytes).expect("create fixture");
    path
}

fn twos_complement(value: i128) -> Vec<u8> {
    let bytes = value.to_be_bytes();
    let redundant = |index: usize| {
        let (head, next) = (bytes[index], bytes[index + 1]);
        (head == 0x00 && next & 0x80 == 0) || (head == 0xff && next & 0x80 != 0)
    };
    let start = (0..bytes.len() - 1)
        .take_while(|&index| redundant(index))
        .count();
    bytes[start..].to_vec()
}

fn write_avro(dir: &Path, precision: usize, scale: usize, values: &[Option<i128>]) -> PathBuf {
    use apache_avro::types::Value;
    let schema = apache_avro::Schema::parse_str(&format!(
        r#"{{"type":"record","name":"Prices","fields":[
            {{"name":"item","type":"string"}},
            {{"name":"price","type":["null",{{"type":"bytes","logicalType":"decimal","precision":{precision},"scale":{scale}}}]}}
        ]}}"#
    ))
    .expect("avro schema");
    let path = dir.join("prices.avro");
    let mut writer = apache_avro::Writer::new(&schema, File::create(&path).expect("create"))
        .expect("avro writer");
    for (index, value) in values.iter().enumerate() {
        let price = match value {
            Some(value) => Value::Union(
                1,
                Box::new(Value::Decimal(apache_avro::Decimal::from(twos_complement(
                    *value,
                )))),
            ),
            None => Value::Union(0, Box::new(Value::Null)),
        };
        writer
            .append_value(Value::Record(vec![
                (
                    "item".to_string(),
                    Value::String(["a", "b", "c", "d"][index].to_string()),
                ),
                ("price".to_string(), price),
            ]))
            .expect("append");
    }
    writer.flush().expect("flush");
    path
}

fn to_xlsx(input: &Path) -> PathBuf {
    let output = input.with_extension("xlsx");
    convert(input, &output, &options_for(OutputFormat::Xlsx), |_| {}).expect("convert to xlsx");
    verify_output(
        input,
        &output,
        OutputFormat::Xlsx,
        3,
        None,
        &iqleb_core::CsvOptions::default(),
        &Default::default(),
    )
    .expect("verify");
    output
}

fn cell(sheet: &str, reference: &str) -> Option<String> {
    let start = sheet.find(&format!("<c r=\"{reference}\""))?;
    let rest = &sheet[start..];
    let end = rest
        .find("</c>")
        .map_or_else(|| rest.find("/>").expect("closed cell") + 2, |end| end + 4);
    Some(rest[..end].to_string())
}

fn number(sheet: &str, reference: &str) -> f64 {
    let cell = cell(sheet, reference).unwrap_or_else(|| panic!("{reference} is written"));
    assert!(!cell.contains("inlineStr"), "{reference}: {cell}");
    let value = cell
        .split("<v>")
        .nth(1)
        .and_then(|rest| rest.split("</v>").next())
        .unwrap_or_else(|| panic!("{reference} has a value: {cell}"));
    value.parse().expect("numeric value")
}

fn assert_prices(xlsx: &Path) {
    let sheet = package_part(xlsx, "xl/worksheets/sheet1.xml");
    assert_eq!(number(&sheet, "B2"), 19.99);
    assert_eq!(number(&sheet, "B3"), 5.0);
    assert_eq!(number(&sheet, "B4"), 1234.5);
    assert!(
        package_part(xlsx, "xl/styles.xml").contains("formatCode=\"0.00\""),
        "the price column carries the scale-2 number format"
    );
}

fn price_batch() -> RecordBatch {
    batch_of(&DataType::Decimal128(10, 2), &PRICES)
}

#[test]
fn parquet_decimals_are_numeric_cells() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_fixture(dir.path(), "parquet", &price_batch());
    assert_prices(&to_xlsx(&input));
}

#[test]
fn orc_decimals_are_numeric_cells() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("prices.orc");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/orc-decimals/prices.orc"),
        &input,
    )
    .expect("copy the ORC fixture");
    assert_prices(&to_xlsx(&input));
}

#[test]
fn arrow_ipc_decimals_are_numeric_cells() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_fixture(dir.path(), "arrow", &price_batch());
    assert_prices(&to_xlsx(&input));
}

#[test]
fn avro_decimals_are_numeric_cells() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_avro(dir.path(), 10, 2, &PRICES);
    assert_prices(&to_xlsx(&input));
}

#[test]
fn decimal256_columns_are_numeric_cells() {
    let dir = tempfile::tempdir().unwrap();
    let batch = batch_of(&DataType::Decimal256(40, 2), &PRICES);
    for extension in ["parquet", "arrow"] {
        let input = write_fixture(dir.path(), extension, &batch);
        assert_prices(&to_xlsx(&input));
    }
}

#[test]
fn decimals_beyond_double_precision_are_stored_as_the_nearest_double() {
    let dir = tempfile::tempdir().unwrap();
    let wide = [Some(1_234_567_890_123_456_789_i128), Some(1)];
    let batch = batch_of(&DataType::Decimal128(20, 2), &wide);
    let input = write_fixture(dir.path(), "parquet", &batch);
    let output = dir.path().join("wide.xlsx");
    convert(&input, &output, &options_for(OutputFormat::Xlsx), |_| {}).expect("convert to xlsx");
    let sheet = package_part(&output, "xl/worksheets/sheet1.xml");
    assert_eq!(
        number(&sheet, "B2"),
        "12345678901234567.89".parse::<f64>().unwrap()
    );
    assert_eq!(number(&sheet, "B3"), 0.01);
}

#[test]
fn null_decimals_stay_empty_cells() {
    let dir = tempfile::tempdir().unwrap();
    let values = [Some(1999), None, Some(123_450)];
    let batch = batch_of(&DataType::Decimal128(10, 2), &values);
    let input = write_fixture(dir.path(), "parquet", &batch);
    let sheet = package_part(&to_xlsx(&input), "xl/worksheets/sheet1.xml");
    assert_eq!(number(&sheet, "B2"), 19.99);
    assert_eq!(cell(&sheet, "B3"), None);
    assert_eq!(number(&sheet, "B4"), 1234.5);
}

#[test]
fn scale_zero_decimals_are_numeric_cells() {
    let dir = tempfile::tempdir().unwrap();
    let values = [Some(42), Some(-7), Some(9_999_999_999)];
    let batch = batch_of(&DataType::Decimal128(10, 0), &values);
    let input = write_fixture(dir.path(), "parquet", &batch);
    let sheet = package_part(&to_xlsx(&input), "xl/worksheets/sheet1.xml");
    assert_eq!(number(&sheet, "B2"), 42.0);
    assert_eq!(number(&sheet, "B3"), -7.0);
    assert_eq!(number(&sheet, "B4"), 9_999_999_999.0);
}

#[test]
fn other_outputs_keep_decimals_as_exact_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_fixture(dir.path(), "parquet", &price_batch());
    let output = input.with_extension("csv");
    convert(&input, &output, &options_for(OutputFormat::Csv), |_| {}).expect("convert to csv");
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "item,price\na,19.99\nb,5.00\nc,1234.50\n"
    );
}
