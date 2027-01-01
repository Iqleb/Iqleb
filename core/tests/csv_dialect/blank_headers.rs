use crate::common;
use common::{convert_to, inspect, schema_of, write_file};
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use rust_xlsxwriter::Workbook;

#[test]
fn blank_header_cells_are_named_by_their_position() {
    let dir = tempfile::tempdir().unwrap();
    for (name, content, names, jsonl) in [
        (
            "by_region.csv",
            ",,sales\nnorth,2024,10\n",
            &["column_1", "column_2", "sales"][..],
            "{\"column_1\":\"north\",\"column_2\":2024,\"sales\":10}\n",
        ),
        (
            "one_index.csv",
            ",sales\nnorth,10\n",
            &["column_1", "sales"][..],
            "{\"column_1\":\"north\",\"sales\":10}\n",
        ),
        (
            "spaces.csv",
            "name, ,\"\",total\na,1,2,3\n",
            &["name", "column_2", "column_3", "total"][..],
            "{\"name\":\"a\",\"column_2\":1,\"column_3\":2,\"total\":3}\n",
        ),
    ] {
        let input = write_file(dir.path(), name, content);
        let inspected: Vec<String> = inspect(&input)
            .columns
            .into_iter()
            .map(|c| c.name)
            .collect();
        assert_eq!(inspected, names, "{name}");
        let output = convert_to(&input, OutputFormat::Jsonl);
        assert_eq!(std::fs::read_to_string(output).unwrap(), jsonl, "{name}");
    }
}

#[test]
fn blank_header_cells_convert_like_the_same_cells_in_a_workbook() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("workbook.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "name").unwrap();
    sheet.write_string(0, 3, "total").unwrap();
    sheet.write_string(1, 0, "a").unwrap();
    sheet.write_row(1, 1, [1, 2, 3]).unwrap();
    workbook.save(&book).unwrap();
    for input in [
        book,
        write_file(dir.path(), "comma.csv", "name,,,total\na,1,2,3\n"),
        write_file(dir.path(), "tab.tsv", "name\t\t\ttotal\na\t1\t2\t3\n"),
    ] {
        let output = convert_to(&input, OutputFormat::Jsonl);
        assert_eq!(
            std::fs::read_to_string(output).unwrap(),
            "{\"name\":\"a\",\"column_2\":1,\"column_3\":2,\"total\":3}\n",
            "{}",
            input.display()
        );
    }
}

#[test]
fn a_generated_name_that_repeats_a_header_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("workbook.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "column_2").unwrap();
    sheet.write_string(0, 2, "x").unwrap();
    sheet.write_row(1, 0, [1, 2, 3]).unwrap();
    workbook.save(&book).unwrap();
    for input in [
        book,
        write_file(dir.path(), "comma.csv", "column_2,,x\n1,2,3\n"),
    ] {
        let output = input.with_extension("parquet");
        let error = convert(&input, &output, &ConvertOptions::default(), |_| {})
            .expect_err("a generated name that repeats a header must be refused");
        assert_eq!(error.kind(), "duplicate-column", "{error}");
        assert_eq!(error.fields(), [("name", "column_2".to_string())]);
    }
}

#[test]
fn a_blank_header_column_widens_under_its_generated_name() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "late.csv",
        format!("id,\n{}1,oops\n", "1,1\n".repeat(10_000)),
    );
    let output = dir.path().join("late.parquet");
    let report = convert(&input, &output, &ConvertOptions::default(), |_| {}).unwrap();
    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
    assert!(
        report.notes[0].contains("'column_2'"),
        "{}",
        report.notes[0]
    );
    assert_eq!(
        schema_of(&inspect(&output)),
        [
            ("id".to_string(), "integer".to_string()),
            ("column_2".to_string(), "string".to_string()),
        ]
    );
}
