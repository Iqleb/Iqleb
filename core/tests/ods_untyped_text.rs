use crate::common::ods_book::{jsonl, stored};
use std::path::{Path, PathBuf};

const CONTENT: &str = r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:calcext="urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0"><office:body><office:spreadsheet><table:table table:name="One">ROWS</table:table></office:spreadsheet></office:body></office:document-content>"#;

fn book(dir: &Path, rows: &str) -> PathBuf {
    stored(dir, "book.ods", CONTENT.replace("ROWS", rows))
}

fn row(cells: &str) -> String {
    format!("<table:table-row>{cells}</table:table-row>")
}

fn text(value: &str) -> String {
    format!(
        r#"<table:table-cell office:value-type="string"><text:p>{value}</text:p></table:table-cell>"#
    )
}

fn untyped(content: &str) -> String {
    format!("<table:table-cell>{content}</table:table-cell>")
}

fn column_v(dir: &Path, cell: &str) -> String {
    let rows = [
        row(&(text("name") + &text("v"))),
        row(&(text("a") + cell)),
        row(&(text("b") + &text("typed"))),
    ]
    .concat();
    let lines = jsonl(&book(dir, &rows)).unwrap();
    let first = lines.lines().next().unwrap().to_owned();
    assert!(
        lines.ends_with("{\"name\":\"b\",\"v\":\"typed\"}\n"),
        "{lines}"
    );
    first
}

#[test]
fn text_in_a_cell_with_no_value_type_is_read_as_text() {
    let dir = tempfile::tempdir().unwrap();
    for (content, expected) in [
        ("<text:p>LOSTCELL</text:p>", "LOSTCELL"),
        ("<text:p/><text:p>second</text:p>", "\\nsecond"),
        ("<text:p>a</text:p><text:p>b</text:p>", "a\\nb"),
        ("<text:p><text:span>span</text:span></text:p>", "span"),
        ("<text:p>&amp;</text:p>", "&"),
        ("<text:p><![CDATA[raw]]></text:p>", "raw"),
        ("<text:p>42</text:p>", "42"),
        (
            "<office:annotation><text:p>note</text:p></office:annotation><text:p>cell</text:p>",
            "cell",
        ),
        (
            "<draw:frame><draw:text-box><text:p>shape</text:p></draw:text-box></draw:frame><text:p>cell</text:p>",
            "cell",
        ),
    ] {
        assert_eq!(
            column_v(dir.path(), &untyped(content)),
            format!("{{\"name\":\"a\",\"v\":\"{expected}\"}}"),
            "{content}"
        );
    }
}

#[test]
fn untyped_text_in_the_header_and_at_the_edges_of_the_sheet_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let cell = |value: &str| untyped(&format!("<text:p>{value}</text:p>"));
    let rows = [
        row(&(cell("name") + &cell("v"))),
        row(&(cell("a") + &cell("b"))),
        row(&("<table:table-cell/>".to_owned() + &cell("last"))),
    ]
    .concat();
    assert_eq!(
        jsonl(&book(dir.path(), &rows)).unwrap(),
        "{\"name\":\"a\",\"v\":\"b\"}\n{\"name\":null,\"v\":\"last\"}\n"
    );
}

#[test]
fn repeated_untyped_text_fills_every_cell_it_stands_for() {
    let dir = tempfile::tempdir().unwrap();
    let rows = row(&(text("x") + &text("y")))
        + r#"<table:table-row table:number-rows-repeated="2"><table:table-cell table:number-columns-repeated="2"><text:p>r</text:p></table:table-cell></table:table-row>"#;
    assert_eq!(
        jsonl(&book(dir.path(), &rows)).unwrap(),
        "{\"x\":\"r\",\"y\":\"r\"}\n{\"x\":\"r\",\"y\":\"r\"}\n"
    );
}

#[test]
fn untyped_text_is_kept_with_renamed_prefixes() {
    let dir = tempfile::tempdir().unwrap();
    let rows = row(&text("v")) + &row(&untyped("<text:p>kept</text:p>"));
    let content = CONTENT
        .replace("ROWS", &rows)
        .replace("office:", "o:")
        .replace(":office=", ":o=")
        .replace("table:", "t:")
        .replace(":table=", ":t=")
        .replace("text:p", "x:p")
        .replace(":text=", ":x=")
        .replace("xmlns:o:", "xmlns:office:")
        .replace("xmlns:t:", "xmlns:table:");
    let path = stored(dir.path(), "renamed.ods", content);
    assert_eq!(jsonl(&path).unwrap(), "{\"v\":\"kept\"}\n");
}

#[test]
fn a_cell_with_no_value_type_and_no_text_stays_null() {
    let dir = tempfile::tempdir().unwrap();
    for cell in [
        "<table:table-cell/>",
        "<table:table-cell></table:table-cell>",
        "<table:table-cell><text:p/></table:table-cell>",
        "<table:table-cell><text:p></text:p></table:table-cell>",
        "<table:table-cell><text:p>\n </text:p></table:table-cell>",
        "<table:table-cell><office:annotation><text:p>note</text:p></office:annotation></table:table-cell>",
        "<table:table-cell><draw:frame><draw:text-box><text:p>shape</text:p></draw:text-box></draw:frame></table:table-cell>",
        r#"<table:table-cell calcext:value-type="error"><text:p>#N/A</text:p></table:table-cell>"#,
    ] {
        assert_eq!(
            column_v(dir.path(), cell),
            "{\"name\":\"a\",\"v\":null}",
            "{cell}"
        );
    }
}

#[test]
fn untyped_text_is_kept_across_the_buffers_of_a_long_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let note = "n".repeat(50_000);
    let mut rows = row(&text("v"));
    let mut expected = String::new();
    for index in 0..3_000 {
        let aside = if index % 100 == 0 {
            format!("<office:annotation><text:p>{note}</text:p></office:annotation>")
        } else {
            String::new()
        };
        rows += &row(&untyped(&format!("{aside}<text:p>row {index}</text:p>")));
        expected += &format!("{{\"v\":\"row {index}\"}}\n");
    }
    assert!(jsonl(&book(dir.path(), &rows)).unwrap() == expected);
}

#[test]
fn a_note_of_several_megabytes_before_the_text_neither_hides_nor_becomes_it() {
    let dir = tempfile::tempdir().unwrap();
    let note = format!(
        "<office:annotation><text:p>{}</text:p></office:annotation>",
        "n".repeat(700).repeat(4_000)
    );
    assert_eq!(
        column_v(
            dir.path(),
            &untyped(&format!("{note}<text:p>cell</text:p>"))
        ),
        "{\"name\":\"a\",\"v\":\"cell\"}"
    );
    assert_eq!(
        column_v(dir.path(), &untyped(&note)),
        "{\"name\":\"a\",\"v\":null}"
    );
}

#[test]
fn untyped_cells_across_the_blocks_of_a_long_sheet_are_all_read_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows = row(&(text("name") + &text("v")));
    let mut expected = String::new();
    for index in 0..4_000 {
        rows +=
            &row(&(text(&format!("n{index}")) + &untyped(&format!("<text:p>v{index}</text:p>"))));
        expected += &format!("{{\"name\":\"n{index}\",\"v\":\"v{index}\"}}\n");
    }
    assert!(jsonl(&book(dir.path(), &rows)).unwrap() == expected);
}
