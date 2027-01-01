use crate::common::options::options_for;
use crate::common::parquet_footer::parquet_bytes;
use arrow::array::{ArrayRef, Decimal128Array, RecordBatch};
use calamine::{open_workbook, Data, Reader, Xlsx};
use iqleb_core::{convert, ConvertOptions, ConvertReport, IqlebError, OutputFormat, TableSplit};
use std::fmt::Write;
use std::path::Path;
use std::sync::Arc;

fn split_by(
    text: &str,
    dir: &Path,
    column: Option<&str>,
    configure: impl FnOnce(&mut ConvertOptions),
) -> Result<ConvertReport, IqlebError> {
    let input = dir.join("in.csv");
    std::fs::write(&input, text).unwrap();
    let mut options = ConvertOptions {
        to: OutputFormat::Xlsx,
        split: column.map(|name| TableSplit::Column(name.to_string())),
        ..Default::default()
    };
    configure(&mut options);
    convert(&input, &dir.join("out.xlsx"), &options, |_| {})
}

fn sheets(dir: &Path) -> Vec<(String, Vec<Vec<Data>>)> {
    let mut book: Xlsx<_> = open_workbook(dir.join("out.xlsx")).unwrap();
    book.worksheets()
        .into_iter()
        .map(|(name, range)| (name, range.rows().map(<[Data]>::to_vec).collect()))
        .collect()
}

fn names_of(text: &str, column: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    split_by(text, dir.path(), Some(column), |_| {}).unwrap();
    sheets(dir.path())
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

#[test]
fn every_value_gets_its_own_sheet() {
    let cities = ["Paris", "Aleppo", "paris", "Paris ", "", "حلب"];
    let mut text = String::from("id,city\n");
    for row in 0..600 {
        let _ = writeln!(text, "{row},{}", cities[row * row / 7 % cities.len()]);
    }
    let dir = tempfile::tempdir().unwrap();
    let report = split_by(&text, dir.path(), Some("city"), |_| {}).unwrap();
    assert_eq!(report.rows, 600);

    let mut order: Vec<&str> = Vec::new();
    for row in 0..600 {
        let city = cities[row * row / 7 % cities.len()];
        if !order.contains(&city) {
            order.push(city);
        }
    }
    let sheets = sheets(dir.path());
    assert_eq!(sheets.len(), order.len());
    for ((name, cells), city) in sheets.iter().zip(&order) {
        assert_eq!(cells[0], ["id", "city"].map(|h| Data::String(h.into())));
        let expected: Vec<Vec<Data>> = (0..600)
            .filter(|row| cities[row * row / 7 % cities.len()] == *city)
            .map(|row| {
                let value = match *city {
                    "" => Data::Empty,
                    city => Data::String(city.into()),
                };
                vec![Data::Float(row as f64), value]
            })
            .collect();
        assert_eq!(cells[1..], expected, "{name}");
    }
    let reported: Vec<_> = report.sheets.iter().map(|sheet| &sheet.name).collect();
    assert_eq!(
        reported,
        sheets.iter().map(|(name, _)| name).collect::<Vec<_>>()
    );
}

#[test]
fn values_are_compared_exactly() {
    assert_eq!(
        names_of("id,city\n1,Paris\n2,paris\n3,Paris \n4,Paris\n", "city"),
        ["Paris", "paris (2)", "Paris "]
    );
}

#[test]
fn sheets_follow_first_appearance() {
    assert_eq!(names_of("k\nc\na\nb\na\nc\n", "k"), ["c", "a", "b"]);
}

#[test]
fn null_and_empty_text_share_one_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let text = "id,k\n1,\"\"\n2,\n3,x\n";
    split_by(text, dir.path(), Some("k"), |_| {}).unwrap();
    let sheets = sheets(dir.path());
    assert_eq!(sheets.len(), 2);
    assert_eq!(sheets[0].0, "(blank)");
    assert_eq!(sheets[0].1.len(), 3);
}

#[test]
fn typed_values_are_named_by_their_text() {
    let text = "whole,part,day,at,flag\n42,1.50,2024-01-31,2024-01-31T10:20:30,true\n7,2.25,2023-12-01,2023-12-01T00:00:00,false\n";
    for (column, names) in [
        ("whole", ["42", "7"]),
        ("part", ["1.5", "2.25"]),
        ("day", ["2024-01-31", "2023-12-01"]),
        ("at", ["2024-01-31T10_20_30", "2023-12-01T00_00_00"]),
        ("flag", ["true", "false"]),
    ] {
        assert_eq!(names_of(text, column), names, "{column}");
    }
}

#[test]
fn a_decimal_keeps_its_scale_in_the_name() {
    let dir = tempfile::tempdir().unwrap();
    let values = Decimal128Array::from(vec![150, 225, 150])
        .with_precision_and_scale(10, 2)
        .unwrap();
    let batch = RecordBatch::try_from_iter([("price", Arc::new(values) as ArrayRef)]).unwrap();
    let input = dir.path().join("in.parquet");
    std::fs::write(&input, parquet_bytes(&batch, None)).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Xlsx,
        split: Some(TableSplit::Column("price".to_string())),
        ..Default::default()
    };
    let report = convert(&input, &dir.path().join("out.xlsx"), &options, |_| {}).unwrap();
    let written: Vec<_> = report
        .sheets
        .iter()
        .map(|sheet| (sheet.name.as_str(), sheet.rows))
        .collect();
    assert_eq!(written, [("1.50", 2), ("2.25", 1)]);
}

#[test]
fn the_name_follows_the_text_a_csv_output_holds() {
    let dir = tempfile::tempdir().unwrap();
    let text = "n\n0.1\n1e21\n-0.0\n123456789.125\n";
    split_by(text, dir.path(), Some("n"), |_| {}).unwrap();
    let names: Vec<String> = sheets(dir.path())
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    let options = options_for(OutputFormat::Tsv);
    let csv = dir.path().join("back.tsv");
    convert(&dir.path().join("in.csv"), &csv, &options, |_| {}).unwrap();
    let written = std::fs::read_to_string(csv).unwrap();
    assert_eq!(names, written.lines().skip(1).collect::<Vec<_>>());
}

#[test]
fn a_file_without_a_header_splits_by_name_and_by_index() {
    for column in ["column_2", "1"] {
        let dir = tempfile::tempdir().unwrap();
        split_by("1,a\n2,b\n", dir.path(), Some(column), |options| {
            options.csv.has_header = false;
        })
        .unwrap();
        let sheets = sheets(dir.path());
        assert_eq!(sheets.len(), 2, "{column}");
        assert_eq!(sheets[0].0, "a");
        assert_eq!(sheets[0].1[0][1], Data::String("column_2".into()));
    }
}

#[test]
fn an_empty_table_gives_one_sheet() {
    assert_eq!(names_of("id,city\n", "city"), ["Sheet1"]);
}

#[test]
fn a_missing_column_leaves_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.xlsx");
    std::fs::write(&out, "kept").unwrap();
    let error = split_by("id,City\n1,x\n", dir.path(), Some("Citty"), |_| {}).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
    let fields = error.fields();
    assert!(fields.contains(&("detailTag", "split-column-not-found".to_string())));
    assert!(fields.contains(&("closest", "City".to_string())));
    assert_eq!(std::fs::read(&out).unwrap(), b"kept");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn too_many_values_leave_the_destination() {
    let text = |rows: usize| {
        (0..rows).fold(String::from("k\n"), |mut text, row| {
            let _ = writeln!(text, "v{row}");
            text
        })
    };
    let dir = tempfile::tempdir().unwrap();
    split_by(&text(200), dir.path(), Some("k"), |_| {}).unwrap();
    assert_eq!(sheets(dir.path()).len(), 200);
    let before = std::fs::read(dir.path().join("out.xlsx")).unwrap();
    let error = split_by(&text(201), dir.path(), Some("k"), |_| {}).unwrap_err();
    assert!(error
        .fields()
        .contains(&("detailTag", "split-too-many-sheets".to_string())));
    assert_eq!(std::fs::read(dir.path().join("out.xlsx")).unwrap(), before);
}

#[test]
#[ignore = "writes more than a million rows; run by hand"]
fn a_large_group_continues() {
    let mut text = String::from("id,k\n");
    for row in 0..1_048_577 {
        let _ = writeln!(text, "{row},{}", if row == 5 { "small" } else { "large" });
    }
    let dir = tempfile::tempdir().unwrap();
    let report = split_by(&text, dir.path(), Some("k"), |_| {}).unwrap();
    let written: Vec<_> = report
        .sheets
        .iter()
        .map(|sheet| (sheet.name.as_str(), sheet.rows))
        .collect();
    assert_eq!(
        written,
        [("large", 1_048_575), ("large (2)", 1), ("small", 1)]
    );
}
