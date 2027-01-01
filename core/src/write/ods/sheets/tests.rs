use super::super::{ODS_MAX_CELL_CHARS, ODS_MAX_COLUMNS};
use super::*;
use arrow::array::{ArrayRef, RecordBatch};
use arrow::datatypes::{DataType, Field, Schema};
use std::io::Read;
use std::sync::Arc;

fn sheet(name: &str, columns: &[&[Option<&str>]]) -> TextSheet {
    let fields: Vec<Field> = (0..columns.len())
        .map(|n| Field::new(format!("c{}", n + 1), DataType::Utf8, true))
        .collect();
    let arrays: Vec<ArrayRef> = columns
        .iter()
        .map(|column| Arc::new(StringArray::from(column.to_vec())) as ArrayRef)
        .collect();
    TextSheet {
        name: name.to_owned(),
        batch: RecordBatch::try_new(Arc::new(Schema::new(fields)), arrays).unwrap(),
    }
}

fn part(sheets: &[TextSheet], name: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.ods");
    write_text_sheets(
        sheets,
        Path::new("in.pdf"),
        Destination {
            path: &output,
            display: &output,
        },
    )
    .unwrap();
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&output).unwrap()).unwrap();
    let mut text = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn written(sheets: &[TextSheet]) -> String {
    part(sheets, "content.xml")
}

#[test]
fn a_missing_or_empty_cell_is_a_covered_cell_and_a_row_of_them_keeps_one_text_cell() {
    let content = written(&[sheet(
        "p1-t1",
        &[&[Some("a"), None, Some("")], &[None, None, Some("")]],
    )]);
    assert!(content.contains(
        "<table:table-row><table:table-cell office:value-type=\"string\"><text:p>a</text:p></table:table-cell><table:table-cell/></table:table-row>"
    ), "{content}");
    assert!(content.contains(
        "<table:table-row><table:table-cell office:value-type=\"string\"><text:p/></table:table-cell><table:table-cell/></table:table-row>"
    ), "{content}");
    assert_eq!(content.matches("<table:table-row>").count(), 3);
}

#[test]
fn consecutive_missing_cells_are_repeated_not_listed() {
    let content = written(&[sheet(
        "p1-t1",
        &[&[Some("a")], &[None], &[None], &[Some("b")]],
    )]);
    assert!(content.contains("<table:table-cell table:number-columns-repeated=\"2\"/>"));
}

#[test]
fn text_is_escaped_and_every_sheet_is_named_in_order() {
    let content = written(&[
        sheet("p1-t1", &[&[Some("a & <b>")]]),
        sheet("p2-t1", &[&[Some("x  y")]]),
    ]);
    assert!(
        content.contains("<text:p>a &amp; &lt;b&gt;</text:p>"),
        "{content}"
    );
    assert!(
        content.contains("<text:p>x <text:s/>y</text:p>"),
        "{content}"
    );
    let first = content.find("table:name=\"p1-t1\"").unwrap();
    let second = content.find("table:name=\"p2-t1\"").unwrap();
    assert!(first < second);
    assert_eq!(content.matches("<table:table-column ").count(), 2);
    assert!(content.contains("table:number-columns-repeated=\"1\"/>"));
}

#[test]
fn a_cell_over_the_character_limit_is_refused_before_it_is_written() {
    let long = "x".repeat(ODS_MAX_CELL_CHARS + 1);
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.ods");
    let refused = write_text_sheets(
        &[sheet("p1-t1", &[&[Some(long.as_str())]])],
        Path::new("in.pdf"),
        Destination {
            path: &output,
            display: &output,
        },
    );
    assert!(refused.is_err());
}

#[test]
fn an_all_empty_row_is_one_text_cell_then_covered_cells_and_never_empty_paragraph_pairs() {
    let content = written(&[sheet("p1-t1", &[&[Some("")], &[Some("")]])]);
    assert_eq!(content.matches(EMPTY_TEXT_CELL).count(), 1, "{content}");
    assert!(!content.contains("<text:p></text:p>"), "{content}");
}

#[test]
fn a_leading_missing_cell_is_covered_before_the_value() {
    let content = written(&[sheet("p1-t1", &[&[None], &[Some("b")]])]);
    assert!(
        content.contains("<table:table-cell/><table:table-cell office:value-type=\"string\">"),
        "{content}"
    );
}

#[test]
fn a_sheet_without_columns_has_no_column_definition() {
    let empty = TextSheet {
        name: "p1-t1".to_owned(),
        batch: RecordBatch::new_empty(Arc::new(Schema::empty())),
    };
    let content = written(&[empty]);
    assert!(!content.contains("<table:table-column"), "{content}");
    assert!(
        content.contains("<table:table table:name=\"p1-t1\"></table:table>"),
        "{content}"
    );
}

#[test]
fn a_long_table_is_flushed_in_chunks_without_losing_or_repeating_a_row() {
    let values: Vec<String> = (0..2000)
        .map(|n| format!("{n:08}-{}", "x".repeat(60)))
        .collect();
    let column: Vec<Option<&str>> = values.iter().map(|v| Some(v.as_str())).collect();
    let content = written(&[sheet("p1-t1", &[&column])]);
    assert_eq!(content.matches("<table:table-row>").count(), 2000);
    for value in [&values[0], &values[999], &values[1999]] {
        assert_eq!(content.matches(value.as_str()).count(), 1);
    }
}

#[test]
fn the_package_is_complete_and_the_document_is_closed() {
    let one = [
        sheet("p1-t1", &[&[Some("a")]]),
        sheet("p2-t1", &[&[Some("b")]]),
    ];
    let content = written(&one);
    assert_eq!(content.matches("</table:table>").count(), 2);
    assert!(content
        .ends_with("</table:table></office:spreadsheet></office:body></office:document-content>"));
    assert_eq!(part(&one, "mimetype"), MIMETYPE);
    assert!(part(&one, "styles.xml").contains("office:document-styles"));
    assert!(part(&one, "meta.xml").contains("office:document-meta"));
    assert!(part(&one, "META-INF/manifest.xml").contains("content.xml"));
}

#[test]
fn more_columns_than_ods_holds_are_refused() {
    let wide: Vec<&[Option<&str>]> = (0..=ODS_MAX_COLUMNS)
        .map(|_| &[Some("a")] as &[Option<&str>])
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.ods");
    let refused = write_text_sheets(
        &[sheet("p1-t1", &wide)],
        Path::new("in.pdf"),
        Destination {
            path: &output,
            display: &output,
        },
    );
    assert!(refused.is_err());
    assert!(!output.exists());
}
