use crate::common::ods_book::{document, stored};
use iqleb_core::{convert, ConvertOptions, OutputFormat, SheetSelector};
use std::path::{Path, PathBuf};

fn text(value: &str) -> String {
    format!(
        r#"<table:table-cell office:value-type="string"><text:p>{value}</text:p></table:table-cell>"#
    )
}

fn boolean(value: &str) -> String {
    format!(
        r#"<table:table-cell office:value-type="boolean" office:boolean-value="{value}"><text:p>x</text:p></table:table-cell>"#
    )
}

fn row(cells: &[&str]) -> String {
    format!("<table:table-row>{}</table:table-row>", cells.concat())
}

fn table(name: &str, rows: &[String]) -> String {
    format!(
        r#"<table:table table:name="{name}">{}</table:table>"#,
        rows.concat()
    )
}

fn hand_built_ods(dir: &Path, tables: &str) -> PathBuf {
    stored(dir, "booleans.ods", document(tables))
}

fn jsonl(book: &Path, sheet: Option<SheetSelector>) -> Result<Vec<String>, String> {
    let output = book.with_extension("jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        sheet,
        ..Default::default()
    };
    convert(book, &output, &options, |_| {}).map_err(|error| error.to_string())?;
    Ok(std::fs::read_to_string(output)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect())
}

fn column_of(values: &[&str]) -> Result<Vec<String>, String> {
    let dir = tempfile::tempdir().unwrap();
    let mut rows = vec![row(&[&text("v")])];
    rows.extend(values.iter().map(|value| row(&[&boolean(value)])));
    jsonl(&hand_built_ods(dir.path(), &table("S", &rows)), None)
}

#[test]
fn xsd_and_calamine_spellings_read_as_their_boolean() {
    assert_eq!(
        column_of(&["true", "false", "1", "0", "TRUE", "FALSE"]).unwrap(),
        [
            r#"{"v":true}"#,
            r#"{"v":false}"#,
            r#"{"v":true}"#,
            r#"{"v":false}"#,
            r#"{"v":true}"#,
            r#"{"v":false}"#,
        ]
    );
}

#[test]
fn a_present_value_that_is_no_accepted_spelling_is_refused() {
    for value in [
        "True", "False", "yes", "", " true", "true ", "t", "on", "2", "-1", "01",
    ] {
        let error = column_of(&["true", value]).unwrap_err();
        assert!(
            error.contains("office:boolean-value") && error.contains(&format!("{value:?}")),
            "{value:?}: {error}"
        );
    }
}

#[test]
fn a_missing_boolean_value_is_null() {
    let dir = tempfile::tempdir().unwrap();
    let missing = r#"<table:table-cell office:value-type="boolean"/>"#;
    let rows = [
        row(&[&text("v")]),
        row(&[&boolean("1")]),
        row(&[missing]),
        row(&[&boolean("0")]),
    ];
    assert_eq!(
        jsonl(&hand_built_ods(dir.path(), &table("S", &rows)), None).unwrap(),
        [r#"{"v":true}"#, r#"{"v":null}"#, r#"{"v":false}"#]
    );
}

#[test]
fn repeated_cells_keep_their_spelling() {
    let dir = tempfile::tempdir().unwrap();
    let repeated = |value: &str, columns: u32| {
        format!(
            r#"<table:table-cell table:number-columns-repeated="{columns}" office:value-type="boolean" office:boolean-value="{value}"><text:p>x</text:p></table:table-cell>"#
        )
    };
    let rows = [
        row(&[&text("a"), &text("b"), &text("c"), &text("d")]),
        format!(
            r#"<table:table-row table:number-rows-repeated="2">{}{}</table:table-row>"#,
            repeated("1", 2),
            repeated("0", 2)
        ),
        row(&[&boolean("0"), &repeated("1", 3)]),
    ];
    assert_eq!(
        jsonl(&hand_built_ods(dir.path(), &table("S", &rows)), None).unwrap(),
        [
            r#"{"a":true,"b":true,"c":false,"d":false}"#,
            r#"{"a":true,"b":true,"c":false,"d":false}"#,
            r#"{"a":false,"b":true,"c":true,"d":true}"#,
        ]
    );
}

#[test]
fn a_formula_result_and_a_covered_cell_follow_the_same_spellings() {
    let dir = tempfile::tempdir().unwrap();
    let formula = r#"<table:table-cell table:formula="of:=1=1" office:value-type="boolean" office:boolean-value="1"><text:p>TRUE</text:p></table:table-cell>"#;
    let covered = r#"<table:covered-table-cell office:value-type="boolean" office:boolean-value="1"><text:p>x</text:p></table:covered-table-cell>"#;
    let rows = [
        row(&[&text("f"), &text("c")]),
        row(&[formula, &boolean("0")]),
        row(&[&boolean("0"), covered]),
    ];
    assert_eq!(
        jsonl(&hand_built_ods(dir.path(), &table("S", &rows)), None).unwrap(),
        [r#"{"f":true,"c":false}"#, r#"{"f":false,"c":true}"#,]
    );
}

#[test]
fn a_column_mixing_text_and_booleans_reads_the_boolean_as_true() {
    let dir = tempfile::tempdir().unwrap();
    let rows = [
        row(&[&text("v")]),
        row(&[&text("a")]),
        row(&[&boolean("1")]),
        row(&[&boolean("0")]),
    ];
    assert_eq!(
        jsonl(&hand_built_ods(dir.path(), &table("S", &rows)), None).unwrap(),
        [r#"{"v":"a"}"#, r#"{"v":"true"}"#, r#"{"v":"false"}"#]
    );
}

#[test]
fn a_string_cell_is_never_read_as_a_boolean() {
    let dir = tempfile::tempdir().unwrap();
    let stray = r#"<table:table-cell office:value-type="string" office:string-value="1" office:boolean-value="yes"><text:p>1</text:p></table:table-cell>"#;
    let rows = [row(&[&text("v")]), row(&[stray])];
    assert_eq!(
        jsonl(&hand_built_ods(dir.path(), &table("S", &rows)), None).unwrap(),
        [r#"{"v":"1"}"#]
    );
}

#[test]
fn an_unaccepted_value_on_another_sheet_does_not_block_this_one() {
    let dir = tempfile::tempdir().unwrap();
    let good = table("good", &[row(&[&text("v")]), row(&[&boolean("1")])]);
    let bad = table("bad", &[row(&[&text("v")]), row(&[&boolean("yes")])]);
    let book = hand_built_ods(dir.path(), &(good + &bad));
    assert_eq!(
        jsonl(&book, Some(SheetSelector::Name("good".into()))).unwrap(),
        [r#"{"v":true}"#]
    );
    assert!(jsonl(&book, Some(SheetSelector::Name("bad".into()))).is_err());
}
