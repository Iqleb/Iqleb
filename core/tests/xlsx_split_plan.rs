use crate::common::arrow_fixtures::write_parquet;
use arrow::array::{ArrayRef, BinaryArray, RecordBatch};
use iqleb_core::{
    convert, plan_split, ConversionCancellation, ConvertOptions, CsvOptions, IqlebError,
    OutputFormat, SplitPlan, TableSplit,
};
use std::num::NonZeroU32;
use std::path::Path;
use std::sync::Arc;

fn plan(input: &Path, split: &TableSplit) -> Result<SplitPlan, IqlebError> {
    plan_split(
        input,
        None,
        &CsvOptions::default(),
        split,
        &ConversionCancellation::new(),
        |_| {},
    )
}

fn by(column: &str) -> TableSplit {
    TableSplit::Column(column.to_string())
}

fn rows(rows: u32) -> TableSplit {
    TableSplit::Rows(NonZeroU32::new(rows).unwrap())
}

fn assert_written_as_planned(input: &Path, split: TableSplit) {
    let planned = plan(input, &split).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Xlsx,
        split: Some(split.clone()),
        ..Default::default()
    };
    let report = convert(input, &input.with_extension("xlsx"), &options, |_| {}).unwrap();
    let expected: Vec<_> = report
        .sheets
        .into_iter()
        .map(|s| (s.name, s.rows))
        .collect();
    let sheets: Vec<_> = planned
        .sheets
        .into_iter()
        .map(|s| (s.name, s.rows))
        .collect();
    assert_eq!(sheets, expected, "{split:?}");
    assert_eq!(planned.rows, Some(report.rows));
}

#[test]
fn the_preview_equals_the_workbook() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    let text = "city,price,day,at,ok,\n\
Paris,1.50,2024-01-31,2024-01-31 10:20,true,x\n\
paris,2,2024-02-01,2024-01-31 10:20,false,\n\
,1.5,,,,x\n\
a/b,,2024-01-31,2024-01-31 10:21,true,y\n\
a_b,-0.0,2024-01-31,2024-01-31 10:21,true,y\n\
\"  \",0,2024-01-31,2024-01-31 10:21,true,history\n\
Paris,1.50,2024-01-31,2024-01-31 10:20,true,x\n";
    std::fs::write(&input, text).unwrap();
    for column in ["city", "price", "day", "at", "ok", "5"] {
        assert_written_as_planned(&input, by(column));
    }
    assert_written_as_planned(&input, rows(3));
    assert_written_as_planned(&input, rows(1_000));
    std::fs::write(&input, "city\n").unwrap();
    assert_written_as_planned(&input, by("city"));
}

#[test]
fn codes_that_look_like_numbers_are_planned_as_the_text_that_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    std::fs::write(&input, "code,n\n1E5,1\n2E3,2\n1E5,3\n").unwrap();
    let planned = plan(&input, &by("code")).unwrap();
    let names: Vec<_> = planned.sheets.iter().map(|sheet| &sheet.name).collect();
    assert_eq!(names, ["1E5", "2E3"]);
    assert_written_as_planned(&input, by("code"));
}

#[test]
fn the_preview_stops_at_the_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    let table = |values: u32| {
        let lines: String = (0..values).map(|n| format!("v{n}\n")).collect();
        std::fs::write(&input, format!("k\n{lines}")).unwrap();
        [
            plan(&input, &by("k")).unwrap(),
            plan(&input, &rows(1)).unwrap(),
        ]
    };
    for full in table(200) {
        assert_eq!(full.sheets.len(), 200);
        assert_eq!((full.rows, full.too_many_sheets), (Some(200), false));
    }
    for stopped in table(201) {
        assert!(stopped.too_many_sheets);
        assert_eq!((stopped.rows, stopped.values), (None, None));
        assert_eq!((stopped.sheets.len(), stopped.sheet_limit), (0, 200));
    }
}

#[test]
fn a_missing_column_a_document_and_a_cancellation_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    std::fs::write(&input, "city\nParis\n").unwrap();
    let missing = plan(&input, &by("City")).unwrap_err();
    assert!(missing.to_string().contains("Did you mean 'city'?"));
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let csv = CsvOptions::default();
    let stopped = plan_split(&input, None, &csv, &by("city"), &cancellation, |_| {});
    assert_eq!(stopped.unwrap_err().kind(), "cancelled");
    let document = dir.path().join("in.md");
    std::fs::write(&document, "# Title\n").unwrap();
    let refused = plan(&document, &by("city")).unwrap_err();
    assert_eq!(refused.kind(), "unsupported-conversion");
    let pdf = dir.path().join("in.pdf");
    std::fs::write(&pdf, "%PDF-1.4\n").unwrap();
    let refused = plan(&pdf, &by("city")).unwrap_err();
    assert_eq!(refused.kind(), "read-failed");
    assert!(refused.to_string().contains("already gets its own sheet"));
}

#[test]
fn late_text_binary_and_nested_values_are_planned_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let late = dir.path().join("late.csv");
    let columns = 6;
    let mut text = String::from("a,b,c,d,e,f\n");
    for row in 0..60_000 {
        let cells: Vec<String> = (0..columns)
            .map(|column| match row == 30_000 + column * 5_000 {
                true => format!("late {column}"),
                false => (row % 7).to_string(),
            })
            .collect();
        text.push_str(&cells.join(","));
        text.push('\n');
    }
    std::fs::write(&late, text).unwrap();
    let output = dir.path().join("late.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let reread = convert(&late, &output, &options, |_| {}).unwrap();
    assert_eq!(reread.notes.len(), 1, "{:?}", reread.notes);
    assert_written_as_planned(&late, by("a"));
    assert_written_as_planned(&late, by("f"));

    let nested = dir.path().join("nested.jsonl");
    let lines = "{\"k\":[1,2]}\n{\"k\":[1]}\n{\"k\":[1,2]}\n{\"k\":null}\n";
    std::fs::write(&nested, lines).unwrap();
    assert_written_as_planned(&nested, by("k"));

    let binary = dir.path().join("binary.parquet");
    let bytes = BinaryArray::from_vec(vec![b"\x00\xff", b"ab", b"\x00\xff"]);
    let batch = RecordBatch::try_from_iter([("k", Arc::new(bytes) as ArrayRef)]).unwrap();
    write_parquet(&binary, &batch);
    assert_written_as_planned(&binary, by("k"));
}

#[test]
fn a_value_longer_than_a_cell_is_refused_like_the_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    std::fs::write(&input, format!("k\nshort\n{}\n", "x".repeat(32_768))).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Xlsx,
        split: Some(by("k")),
        ..Default::default()
    };
    let output = input.with_extension("xlsx");
    let converted = convert(&input, &output, &options, |_| {}).unwrap_err();
    let planned = plan(&input, &by("k")).unwrap_err();
    assert_eq!(planned.kind(), "excel-cell-length");
    assert_eq!(planned.to_string(), converted.to_string());
}
