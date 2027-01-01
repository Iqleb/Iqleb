use super::docx_import_support::{
    body_document, diagnostic_constructs, document_parts, fixture, table_cell_texts, texts,
};
use iqleb_core::rich_content::read_docx;

const DELETED: &str = r#"<w:tcPr><w:cellDel w:id="9" w:author="A"/></w:tcPr>"#;

fn cell(properties: &str, text: &str) -> String {
    format!("<w:tc>{properties}<w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>")
}

fn table(rows: &[&[(&str, &str)]]) -> (Vec<Vec<String>>, Vec<String>) {
    let grid = r#"<w:gridCol w:w="1"/>"#.repeat(3);
    let rows = rows
        .iter()
        .map(|row| {
            let cells = row
                .iter()
                .map(|(properties, text)| cell(properties, text))
                .collect::<String>();
            format!("<w:tr><w:trPr/>{cells}</w:tr>")
        })
        .collect::<String>();
    let body = format!("<w:tbl><w:tblGrid>{grid}</w:tblGrid>{rows}</w:tbl>");
    let (_temp, path) = fixture(&document_parts(&body_document(&body)));
    let report = read_docx(&path).expect("tracked cell table imports");
    let cells = table_cell_texts(&report.document).concat();
    let constructs = diagnostic_constructs(&report.document)
        .iter()
        .map(|construct| construct.to_string())
        .collect();
    (cells, constructs)
}

#[test]
fn a_tracked_column_deletion_leaves_a_narrower_table() {
    let (cells, constructs) = table(&[
        &[("", "A1"), (DELETED, "B1"), ("", "C1")],
        &[("", "A2"), (DELETED, "B2"), ("", "C2")],
    ]);
    assert_eq!(cells, texts(&[&["A1", "C1"], &["A2", "C2"]]));
    assert_eq!(constructs, ["tracked changes"]);
}

#[test]
fn a_row_whose_cells_are_all_deleted_is_dropped() {
    let (cells, constructs) = table(&[
        &[("", "A1"), ("", "B1"), ("", "C1")],
        &[(DELETED, "A2"), (DELETED, "B2"), (DELETED, "C2")],
    ]);
    assert_eq!(cells, texts(&[&["A1", "B1", "C1"]]));
    assert_eq!(constructs, ["tracked changes"]);
}

#[test]
fn a_table_of_one_row_without_cells_or_deletions_is_still_noted_as_empty() {
    let (cells, constructs) = table(&[&[]]);
    assert!(cells.is_empty());
    assert_eq!(constructs, ["empty table"]);
}
