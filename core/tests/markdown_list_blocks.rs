use std::fs;
use std::io::Read;

use iqleb_core::rich_content::{
    read_docx, read_markdown, write_docx, write_markdown, Document, DocumentBlock, DocumentSection,
    ListItem, Paragraph, Run, SimpleTable, TableCell, TableRow,
};
use zip::ZipArchive;

const TABLE: &str = "| h |\n| --- |\n| c |";

fn through_docx(markdown: &str) -> (String, String) {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = directory.path().join("blocks.docx");
    let document = read_markdown(markdown).expect("read markdown").document;
    write_docx(&document, &output).expect("write docx");
    let mut xml = String::new();
    ZipArchive::new(fs::File::open(&output).expect("open package"))
        .expect("ZIP package")
        .by_name("word/document.xml")
        .expect("document part")
        .read_to_string(&mut xml)
        .expect("UTF-8 part");
    let reopened = read_docx(&output).expect("reopen").document;
    (xml, write_markdown(&reopened).expect("markdown").markdown)
}

fn tables(markdown: &str) -> Vec<Option<u8>> {
    read_markdown(markdown)
        .expect("read markdown")
        .document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Table(SimpleTable { list_level, .. }) => Some(*list_level),
            _ => None,
        })
        .collect()
}

#[test]
fn a_table_in_an_item_records_its_item_level() {
    assert_eq!(
        tables("- a\n\n  | h |\n  |---|\n  | c |\n\n- b\n"),
        [Some(0)]
    );
    assert_eq!(
        tables("- a\n  - b\n\n    | h |\n    |---|\n    | c |\n"),
        [Some(1)]
    );
    assert_eq!(tables("- a\n\n| h |\n|---|\n| c |\n\n- b\n"), [None]);
    assert_eq!(tables("| h |\n|---|\n| c |\n"), [None]);
}

#[test]
fn a_table_in_an_item_is_indented_in_word_and_read_back_into_its_item() {
    let (xml, markdown) = through_docx("- a\n\n  | h |\n  |---|\n  | c |\n\n- b\n");
    assert!(xml.contains("<w:tblInd w:w=\"720\" w:type=\"dxa\"/>"));
    assert_eq!(
        markdown,
        format!("- a\n\n  {TABLE}\n\n- b\n").replace("\n| ", "\n  | ")
    );
}

#[test]
fn a_table_after_a_list_stays_flush_and_ends_the_list() {
    let (xml, markdown) = through_docx("- a\n\n| h |\n|---|\n| c |\n\n- b\n");
    assert!(!xml.contains("w:tblInd"));
    assert_eq!(markdown, format!("- a\n\n{TABLE}\n\n- b\n"));
}

#[test]
fn a_table_in_a_nested_item_keeps_its_depth() {
    let (xml, markdown) = through_docx("- a\n  - b\n\n    | h |\n    |---|\n    | c |\n\n  - d\n");
    assert!(xml.contains("<w:tblInd w:w=\"1440\" w:type=\"dxa\"/>"));
    assert_eq!(
        markdown,
        "- a\n\n  - b\n\n    | h |\n    | --- |\n    | c |\n\n  - d\n"
    );
}

#[test]
fn a_table_nested_deeper_than_word_allows_records_the_last_level() {
    let nested: String = (0..11)
        .map(|depth| format!("{}- item\n", "  ".repeat(depth)))
        .collect();
    let indent = "  ".repeat(11);
    let markdown = format!("{nested}\n{indent}| h |\n{indent}|---|\n{indent}| c |\n");
    assert_eq!(tables(&markdown), [Some(8)]);
}

#[test]
fn a_table_in_an_outer_item_after_a_nested_item_closes_the_sub_list() {
    let (_, markdown) = through_docx("- a\n  - b\n\n  | h |\n  |---|\n  | c |\n\n- e\n");
    assert_eq!(
        markdown,
        "- a\n\n  - b\n\n  | h |\n  | --- |\n  | c |\n\n- e\n"
    );
}

#[test]
fn a_table_in_a_numbered_item_keeps_the_numbering() {
    let (_, markdown) = through_docx("1. a\n\n   | h |\n   |---|\n   | c |\n\n2. b\n");
    assert_eq!(markdown, "1. a\n\n   | h |\n   | --- |\n   | c |\n\n2. b\n");
}

#[test]
fn a_table_in_each_of_two_items_keeps_its_item() {
    let source = "- a\n\n  | h |\n  | --- |\n  | c |\n\n- b\n\n  | h |\n  | --- |\n  | c |\n";
    let (_, markdown) = through_docx(source);
    assert_eq!(markdown, source);
}

#[test]
fn a_table_in_a_right_to_left_item_keeps_its_cells() {
    let (_, markdown) =
        through_docx("- \u{5e9}\u{5dc}\u{5d5}\u{5dd}\n\n  | \u{5d0} |\n  |---|\n  | \u{5d1} |\n");
    assert_eq!(
        markdown,
        "- \u{5e9}\u{5dc}\u{5d5}\u{5dd}\n\n  | \u{5d0} |\n  | --- |\n  | \u{5d1} |\n"
    );
}

#[test]
fn the_markdown_written_for_a_table_in_an_item_is_valid_and_stable() {
    let (_, once) = through_docx("- a\n\n  | h |\n  |---|\n  | c |\n\n- b\n");
    let (_, twice) = through_docx(&once);
    assert_eq!(once, twice);
}

#[test]
fn a_heading_in_an_item_keeps_its_bullet() {
    let (xml, markdown) = through_docx("- # Title\n- next\n");
    assert!(xml.contains("<w:numPr>"));
    assert_eq!(markdown, "- # Title\n\n- next\n");
}

#[test]
fn a_heading_in_a_numbered_item_keeps_its_number() {
    let (_, markdown) = through_docx("1. # Title\n2. next\n");
    assert_eq!(markdown, "1. # Title\n\n2. next\n");
}

#[test]
fn a_heading_in_a_nested_item_keeps_its_depth() {
    let (_, markdown) = through_docx("- a\n  - ## Sub\n  - b\n");
    assert_eq!(markdown, "- a\n\n  - ## Sub\n\n  - b\n");
}

#[test]
fn a_heading_outside_a_list_is_unchanged() {
    let (_, markdown) = through_docx("# Title\n\n- a\n\n## Next\n");
    assert_eq!(markdown, "# Title\n\n- a\n\n## Next\n");
}

fn table_width(xml: &str) -> i64 {
    let marker = "<w:tblW w:w=\"";
    let start = xml.find(marker).expect("table width") + marker.len();
    xml[start..]
        .split('"')
        .next()
        .and_then(|width| width.parse().ok())
        .expect("numeric width")
}

#[test]
fn a_table_in_an_item_is_narrowed_by_its_indent() {
    let flush = table_width(&through_docx("- a\n\n| h |\n|---|\n| c |\n").0);
    let item = table_width(&through_docx("- a\n\n  | h |\n  |---|\n  | c |\n").0);
    let nested = table_width(&through_docx("- a\n  - b\n\n    | h |\n    |---|\n    | c |\n").0);
    assert_eq!((flush - item, flush - nested), (720, 1440));
}

#[test]
fn a_table_after_a_numbered_list_does_not_continue_its_numbering() {
    let (_, markdown) = through_docx("1. a\n\n| h |\n|---|\n| c |\n\n5. b\n");
    assert_eq!(markdown, format!("1. a\n\n{TABLE}\n\n5. b\n"));
}

#[test]
fn a_table_in_an_outer_item_closes_the_sub_list_numbering() {
    let (_, markdown) = through_docx("- a\n  1. b\n\n  | h |\n  |---|\n  | c |\n\n  3. c\n");
    assert_eq!(
        markdown,
        "- a\n\n  1. b\n\n  | h |\n  | --- |\n  | c |\n\n  3. c\n"
    );
}

fn empty_item_with_tables() -> Document {
    let table = || SimpleTable {
        header: true,
        rows: vec![
            TableRow {
                cells: vec![TableCell {
                    paragraphs: vec![Paragraph {
                        runs: vec![Run {
                            text: "h".into(),
                            ..Run::default()
                        }],
                        ..Paragraph::default()
                    }],
                }],
            },
            TableRow {
                cells: vec![TableCell {
                    paragraphs: vec![Paragraph {
                        runs: vec![Run {
                            text: "c".into(),
                            ..Run::default()
                        }],
                        ..Paragraph::default()
                    }],
                }],
            },
        ],
        list_level: Some(0),
        direction: Default::default(),
    };
    Document {
        sections: vec![DocumentSection {
            blocks: vec![
                DocumentBlock::Paragraph(Paragraph {
                    list: Some(ListItem {
                        level: 0,
                        number: None,
                        marker: "\u{2022}".into(),
                    }),
                    ..Paragraph::default()
                }),
                DocumentBlock::Table(table()),
                DocumentBlock::Table(table()),
            ],
            ..DocumentSection::default()
        }],
        ..Document::default()
    }
}

#[test]
fn tables_in_an_empty_item_follow_its_marker_without_a_blank_line() {
    let markdown = write_markdown(&empty_item_with_tables())
        .expect("markdown")
        .markdown;
    assert_eq!(
        markdown,
        "-\n  | h |\n  | --- |\n  | c |\n\n  | h |\n  | --- |\n  | c |\n"
    );
}

#[test]
fn a_table_with_no_open_item_at_its_level_is_written_flush() {
    let mut document = empty_item_with_tables();
    document.sections[0].blocks.remove(0);
    let markdown = write_markdown(&document).expect("markdown").markdown;
    assert_eq!(markdown, "| h |\n| --- |\n| c |\n\n| h |\n| --- |\n| c |\n");
}
