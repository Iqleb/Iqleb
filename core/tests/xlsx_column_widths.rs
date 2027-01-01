use crate::common::ipc_file::ipc_file;
use crate::common::options::options_for;
use crate::common::packages::zip_part;
use crate::common::write_file;
use arrow::array::{
    ArrayRef, BooleanArray, Date32Array, Float64Array, Int64Array, RecordBatch, StringArray,
    TimestampMicrosecondArray,
};
use iqleb_core::{convert, OutputFormat};
use std::path::Path;
use std::sync::Arc;

fn widths_of(csv: &str) -> Vec<f64> {
    parse_widths(&sheet_of(csv))
}

fn sheet_of(csv: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "t.csv", csv);
    let output = dir.path().join("t.xlsx");
    convert(&input, &output, &options_for(OutputFormat::Xlsx), |_| {}).unwrap();
    sheet_xml(&output)
}

fn sheet_xml(package: &Path) -> String {
    zip_part(package, "xl/worksheets/sheet1.xml")
}

fn parse_widths(sheet: &str) -> Vec<f64> {
    let cols = sheet
        .split_once("<cols>")
        .and_then(|(_, rest)| rest.split_once("</cols>"))
        .map(|(cols, _)| cols)
        .unwrap_or_default();
    let mut widths = Vec::new();
    for col in cols.split("<col ").skip(1) {
        let attribute = |name: &str| -> f64 {
            let rest = col.split_once(&format!("{name}=\"")).unwrap().1;
            rest.split_once('"').unwrap().0.parse().unwrap()
        };
        let (min, max) = (attribute("min") as usize, attribute("max") as usize);
        widths.resize(max, 0.0);
        widths[min - 1..max].fill(attribute("width"));
    }
    widths
}

#[test]
fn typed_columns_fit_what_the_writer_wrote() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("t.arrow");
    let columns: [(&str, ArrayRef); 6] = [
        ("d", Arc::new(Date32Array::from(vec![19_737, 19_782]))),
        (
            "t",
            Arc::new(TimestampMicrosecondArray::from(vec![
                1_705_314_600_000_000,
                1_709_251_199_000_000,
            ])),
        ),
        ("i", Arc::new(Int64Array::from(vec![1_000_000_000_123, 5]))),
        ("f", Arc::new(Float64Array::from(vec![1_234_567.5, 0.25]))),
        ("b", Arc::new(BooleanArray::from(vec![true, false]))),
        ("s", Arc::new(StringArray::from(vec!["Ada Lovelace", "G"]))),
    ];
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    std::fs::write(&input, ipc_file(&batch)).unwrap();
    let output = dir.path().join("t.xlsx");
    convert(&input, &output, &options_for(OutputFormat::Xlsx), |_| {}).unwrap();
    let widths = parse_widths(&sheet_xml(&output));
    assert_eq!(widths.len(), 6);
    assert!((12.7..12.8).contains(&widths[0]), "{widths:?}");
    assert!((21.7..21.8).contains(&widths[1]), "{widths:?}");
    assert!((22.7..22.8).contains(&widths[2]), "{widths:?}");
    assert!((22.7..22.8).contains(&widths[3]), "{widths:?}");
    assert!((9.0..9.2).contains(&widths[4]), "{widths:?}");
    assert!((14.7..14.8).contains(&widths[5]), "{widths:?}");
}

#[test]
fn a_header_longer_than_the_default_widens_its_column() {
    let widths = widths_of("a_rather_long_header,b\nx,y\n");
    assert!((22.7..22.8).contains(&widths[0]), "{widths:?}");
    assert!((9.0..9.2).contains(&widths[1]), "{widths:?}");
}

#[test]
fn wide_characters_count_twice_and_combining_marks_not_at_all() {
    let cjk = "漢字漢字漢字漢字漢字";
    let combining = "e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}";
    let emoji = "😀😀😀😀😀😀😀😀😀😀";
    let widths = widths_of(&format!("a,b,c\n{cjk},{combining},{emoji}\n"));
    assert!((22.7..22.8).contains(&widths[0]), "{widths:?}");
    assert!((18.7..18.8).contains(&widths[1]), "{widths:?}");
    assert!((22.7..22.8).contains(&widths[2]), "{widths:?}");
}

#[test]
fn one_huge_text_value_is_capped() {
    let widths = widths_of(&format!(
        "a,b\n{},{}\n",
        "x".repeat(30_000),
        "y".repeat(100)
    ));
    assert!((60.7..60.8).contains(&widths[0]), "{widths:?}");
    assert!((60.7..60.8).contains(&widths[1]), "{widths:?}");
}

#[test]
fn only_the_first_batch_is_sampled() {
    let mut early = String::from("a,b\n");
    early.push_str(&format!("{},1\n", "e".repeat(30)));
    let mut late = String::from("a,b\n");
    for _ in 0..40_000 {
        late.push_str("s,1\n");
    }
    late.push_str(&format!("{},1\n", "l".repeat(30)));
    let mut inside = String::from("a,b\n");
    for _ in 0..3_000 {
        inside.push_str("s,1\n");
    }
    inside.push_str(&format!("{},1\n", "i".repeat(30)));
    let early_widths = widths_of(&early);
    let late_widths = widths_of(&late);
    let inside_widths = widths_of(&inside);
    assert!(inside_widths[0] < 9.2, "{inside_widths:?}");
    assert!((32.7..32.8).contains(&early_widths[0]), "{early_widths:?}");
    assert!(late_widths[0] < 9.2, "{late_widths:?}");
}

#[test]
fn equal_adjacent_widths_share_one_col_range_and_empty_sheets_still_get_widths() {
    let header: Vec<String> = (0..16_384).map(|i| format!("c{i}")).collect();
    let sheet = sheet_of(&format!("{}\n", header.join(",")));
    assert_eq!(sheet.matches("<col ").count(), 1);
    let widths = parse_widths(&sheet);
    assert_eq!(widths.len(), 16_384);
    assert!(widths.iter().all(|w| *w >= 8.43));
}
