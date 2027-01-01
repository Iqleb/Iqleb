use super::docx_import_support::{
    body_document, diagnostic_constructs, document_parts, fixture, paragraph, paragraph_texts,
    table_cell_texts, texts, Parts,
};
use crate::common::{to_markdown, to_plain_text};
use iqleb_core::rich_content::read_docx;
use iqleb_core::rich_content::DocumentBlock;
use std::fs::{self};
use std::path::PathBuf;
use tempfile::TempDir;

#[test]
fn tracked_changes_are_noted_once_however_many_the_document_holds() {
    let body = (0..1025)
        .map(|n| {
            format!(
                r#"<w:p><w:r><w:t xml:space="preserve">Line {n} </w:t></w:r><w:ins w:id="{n}" w:author="Editor" w:date="2026-09-01T00:00:00Z"><w:r><w:t>added</w:t></w:r></w:ins></w:p>"#
            )
        })
        .collect::<String>();
    let (_temp, path) = fixture(&document_parts(&body_document(&body)));
    let report = read_docx(&path).expect("1,025 tracked insertions must not refuse the import");
    assert_eq!(paragraph_texts(&report.document).len(), 1025);
    assert_eq!(diagnostic_constructs(&report.document), ["tracked changes"]);
}

const WRAPPED_TEXT_BODY: &str = r#"
<w:p><w:r><w:t xml:space="preserve">The fee is </w:t></w:r><w:ins w:id="1" w:author="A"><w:r><w:t>$40</w:t></w:r></w:ins><w:del w:id="2" w:author="A"><w:r><w:delText>$50</w:delText></w:r></w:del><w:moveFrom w:id="3" w:author="A"><w:r><w:t>moved away</w:t></w:r></w:moveFrom><w:r><w:t xml:space="preserve"> per month.</w:t></w:r></w:p>
<w:customXml w:element="customer"><w:p><w:r><w:t xml:space="preserve">Customer: </w:t></w:r><w:sdt><w:sdtPr><w:alias w:val="x"/></w:sdtPr><w:sdtEndPr/><w:sdtContent><w:r><w:t>ACME Corp</w:t></w:r></w:sdtContent></w:sdt></w:p></w:customXml>
<w:p><w:r><w:t xml:space="preserve">See page </w:t></w:r><w:fldSimple w:instr=" PAGEREF _Toc1 \\h "><w:r><w:t>7</w:t></w:r></w:fldSimple><w:r><w:t xml:space="preserve"> for details.</w:t></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">Meet in </w:t></w:r><w:smartTag w:uri="urn:schemas-microsoft-com:office:smarttags" w:element="City"><w:smartTagPr><w:attr w:name="n" w:val="v"/></w:smartTagPr><w:r><w:t>Seattle</w:t></w:r></w:smartTag></w:p>
<w:sdt><w:sdtPr/><w:sdtContent><w:p><w:r><w:t>Block content control paragraph.</w:t></w:r></w:p></w:sdtContent></w:sdt>
<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="1"/><w:gridCol w:w="1"/></w:tblGrid><w:sdt><w:sdtContent><w:tr><w:trPr/><w:tc><w:p><w:r><w:t>Signed by</w:t></w:r></w:p></w:tc><w:sdt><w:sdtContent><w:tc><w:sdt><w:sdtContent><w:p><w:r><w:t>Jane Doe</w:t></w:r></w:p></w:sdtContent></w:sdt></w:tc></w:sdtContent></w:sdt></w:tr></w:sdtContent></w:sdt></w:tbl>
<w:p><w:hyperlink w:anchor="top"><w:ins w:id="5" w:author="A"><w:r><w:t xml:space="preserve">Go to </w:t></w:r></w:ins><w:fldSimple w:instr="X"><w:r><w:t>section</w:t></w:r></w:fldSimple></w:hyperlink></w:p>
"#;

#[test]
fn tracked_insertions_and_content_wrappers_keep_their_text_everywhere() {
    let (temp, path) = fixture(&document_parts(&body_document(WRAPPED_TEXT_BODY)));
    let report = read_docx(&path).expect("wrapped text imports");
    assert_eq!(
        paragraph_texts(&report.document),
        [
            "The fee is $40 per month.",
            "Customer: ACME Corp",
            "See page 7 for details.",
            "Meet in Seattle",
            "Block content control paragraph.",
            "Go to section",
        ]
    );
    assert_eq!(
        table_cell_texts(&report.document),
        [[["Signed by", "Jane Doe"]]]
    );
    assert_eq!(diagnostic_constructs(&report.document), ["tracked changes"]);

    let text_path = temp.path().join("wrapped.txt");
    to_plain_text(&path, &text_path).expect("plain-text conversion");
    let text = fs::read_to_string(text_path).expect("plain text");
    for expected in [
        "The fee is $40 per month.",
        "Customer: ACME Corp",
        "See page 7 for details.",
        "Meet in Seattle",
        "Block content control paragraph.",
        "Signed by | Jane Doe",
        "Go to section",
    ] {
        assert!(text.contains(expected), "{expected:?} missing from {text}");
    }
    assert!(
        !text.contains("$50") && !text.contains("moved away"),
        "{text}"
    );

    let markdown_path = temp.path().join("wrapped.md");
    to_markdown(&path, &markdown_path).expect("Markdown conversion");
    let markdown = fs::read_to_string(markdown_path).expect("Markdown");
    for expected in [
        "The fee is \\$40 per month.",
        "Customer: ACME Corp",
        "See page 7 for details.",
        "Meet in Seattle",
        "Block content control paragraph.",
        "| Signed by | Jane Doe |",
        "Go to",
        "section",
    ] {
        assert!(
            markdown.contains(expected),
            "{expected:?} missing from {markdown}"
        );
    }
    assert!(
        !markdown.contains("$50") && !markdown.contains("moved away"),
        "{markdown}"
    );
}

const DELETED: &str = r#"<w:del w:id="9" w:author="A"/>"#;
const INSERTED: &str = r#"<w:ins w:id="8" w:author="A"/>"#;

fn tracked_row(properties: &str, cells: &[&str]) -> String {
    let cells = cells
        .iter()
        .map(|text| {
            let run = if properties == DELETED {
                format!(r#"<w:del w:id="9" w:author="A"><w:r><w:delText>{text}</w:delText></w:r></w:del>"#)
            } else {
                format!("<w:r><w:t>{text}</w:t></w:r>")
            };
            format!("<w:tc><w:p>{run}</w:p></w:tc>")
        })
        .collect::<String>();
    format!("<w:tr><w:trPr>{properties}</w:trPr>{cells}</w:tr>")
}

fn plain_row(cells: &[&str]) -> String {
    tracked_row("", cells)
}

fn table_rows(rows: &[String]) -> (TempDir, PathBuf, Vec<Vec<String>>) {
    let body = format!("<w:tbl>{}</w:tbl>", rows.concat());
    let (temp, path) = fixture(&document_parts(&body_document(&body)));
    let report = read_docx(&path).expect("tracked row table imports");
    let cells = table_cell_texts(&report.document).concat();
    (temp, path, cells)
}

#[test]
fn rows_deleted_by_tracked_changes_are_dropped_wherever_they_sit() {
    let header = plain_row(&["Item", "Price"]);
    let tea = tracked_row(DELETED, &["Tea", "3.00"]);
    let coffee = plain_row(&["Coffee", "4.50"]);
    let old = tracked_row(DELETED, &["Old", "Header"]);
    for (rows, expected) in [
        (
            vec![header.clone(), tea.clone(), coffee.clone()],
            texts(&[&["Item", "Price"], &["Coffee", "4.50"]]),
        ),
        (
            vec![old.clone(), header.clone(), coffee.clone()],
            texts(&[&["Item", "Price"], &["Coffee", "4.50"]]),
        ),
        (
            vec![header.clone(), coffee.clone(), tea.clone()],
            texts(&[&["Item", "Price"], &["Coffee", "4.50"]]),
        ),
        (
            vec![
                header.clone(),
                tracked_row(INSERTED, &["New", "9.00"]),
                tea.clone(),
            ],
            texts(&[&["Item", "Price"], &["New", "9.00"]]),
        ),
    ] {
        let (_temp, path, cells) = table_rows(&rows);
        assert_eq!(cells, expected);
        let report = read_docx(&path).expect("imports");
        assert_eq!(diagnostic_constructs(&report.document), ["tracked changes"]);
    }
}

#[test]
fn a_table_whose_rows_are_all_deleted_is_omitted_without_an_empty_table_note() {
    let rows = [
        tracked_row(DELETED, &["Item", "Price"]),
        tracked_row(DELETED, &["Tea", "3.00"]),
    ];
    let body = format!(
        "<w:tbl>{}</w:tbl><w:p><w:r><w:t>After</w:t></w:r></w:p>",
        rows.concat()
    );
    let (temp, path) = fixture(&document_parts(&body_document(&body)));
    let report = read_docx(&path).expect("imports");
    assert!(report
        .document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .all(|block| !matches!(block, DocumentBlock::Table(_))));
    assert_eq!(diagnostic_constructs(&report.document), ["tracked changes"]);
    let markdown_path = temp.path().join("out.md");
    to_markdown(&path, &markdown_path).expect("Markdown");
    assert_eq!(
        fs::read_to_string(markdown_path).expect("Markdown").trim(),
        "After"
    );
}

#[test]
fn a_deleted_row_is_dropped_with_its_text_nested_tables_and_merges() {
    let kept_text = r#"<w:tr><w:trPr><w:del w:id="9" w:author="A"/></w:trPr><w:tc><w:p><w:r><w:t>Still typed</w:t></w:r></w:p></w:tc></w:tr>"#;
    let nested = r#"<w:tr><w:trPr><w:del w:id="9" w:author="A"/></w:trPr><w:tc><w:tbl><w:tr><w:tc><w:p><w:r><w:t>Inner</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/></w:tc></w:tr>"#;
    let merged = r#"<w:tr><w:trPr><w:del w:id="9" w:author="A"/></w:trPr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Wide</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p/></w:tc></w:tr>"#;
    let rows = [
        plain_row(&["A", "B"]),
        kept_text.to_owned(),
        nested.to_owned(),
        merged.to_owned(),
    ];
    let (_temp, path, cells) = table_rows(&rows);
    assert_eq!(cells, texts(&[&["A", "B"]]));
    let report = read_docx(&path).expect("imports");
    assert_eq!(diagnostic_constructs(&report.document), ["tracked changes"]);
}

#[test]
fn deleted_rows_leave_no_blank_row_in_markdown_or_plain_text() {
    let rows = [
        tracked_row(DELETED, &["Old", "Header"]),
        plain_row(&["Item", "Price"]),
        tracked_row(DELETED, &["Tea", "3.00"]),
        plain_row(&["Coffee", "4.50"]),
    ];
    let (temp, path, _) = table_rows(&rows);
    let markdown_path = temp.path().join("out.md");
    to_markdown(&path, &markdown_path).expect("Markdown");
    assert_eq!(
        fs::read_to_string(markdown_path).expect("Markdown").trim(),
        "| Item | Price |\n| --- | --- |\n| Coffee | 4.50 |"
    );
    let text_path = temp.path().join("out.txt");
    to_plain_text(&path, &text_path).expect("plain text");
    assert_eq!(
        fs::read_to_string(text_path).expect("plain text").trim(),
        "Item | Price\nCoffee | 4.50"
    );
}

const MARK_DELETED: &str =
    r#"<w:pPr><w:rPr><w:del w:id="1" w:author="A" w:date="2024-01-01T00:00:00Z"/></w:rPr></w:pPr>"#;

fn body_paragraph_texts(body: &str) -> (Vec<String>, Vec<String>) {
    let (_temp, path) = fixture(&document_parts(&body_document(body)));
    let report = read_docx(&path).expect("tracked paragraph marks import");
    let constructs = diagnostic_constructs(&report.document)
        .into_iter()
        .map(str::to_owned)
        .collect();
    (paragraph_texts(&report.document), constructs)
}

#[test]
fn a_deleted_paragraph_mark_joins_the_paragraph_with_the_next_one() {
    let body = [
        paragraph(MARK_DELETED, "First half "),
        paragraph("", "second half joined."),
        paragraph(MARK_DELETED, "A "),
        paragraph(MARK_DELETED, "B "),
        paragraph("", "C"),
        paragraph("", "Separate"),
    ]
    .concat();
    let (texts, constructs) = body_paragraph_texts(&body);
    assert_eq!(
        texts,
        ["First half second half joined.", "A B C", "Separate"]
    );
    assert_eq!(constructs, ["tracked changes"]);
}

#[test]
fn a_deleted_paragraph_mark_with_deleted_runs_removes_the_paragraph() {
    let deleted = format!(
        r#"<w:p>{MARK_DELETED}<w:del w:id="2" w:author="A"><w:r><w:delText>gone</w:delText></w:r></w:del></w:p>"#
    );
    let (texts, constructs) =
        body_paragraph_texts(&[paragraph("", "Before"), deleted, paragraph("", "After")].concat());
    assert_eq!(texts, ["Before", "After"]);
    assert_eq!(constructs, ["tracked changes"]);
}

#[test]
fn an_inserted_then_deleted_paragraph_mark_is_joined() {
    let both = r#"<w:pPr><w:rPr><w:ins w:id="1" w:author="A"/><w:del w:id="2" w:author="B"/></w:rPr></w:pPr>"#;
    let (texts, _) =
        body_paragraph_texts(&[paragraph(both, "One "), paragraph("", "two")].concat());
    assert_eq!(texts, ["One two"]);
}

#[test]
fn an_inserted_paragraph_mark_alone_does_not_join() {
    let inserted = r#"<w:pPr><w:rPr><w:ins w:id="1" w:author="A"/></w:rPr></w:pPr>"#;
    let (texts, _) =
        body_paragraph_texts(&[paragraph(inserted, "One"), paragraph("", "two")].concat());
    assert_eq!(texts, ["One", "two"]);
}

#[test]
fn a_joined_paragraph_takes_the_properties_of_the_last_paragraph() {
    let heading = r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/><w:rPr><w:del w:id="1" w:author="A"/></w:rPr></w:pPr><w:r><w:t xml:space="preserve">Title </w:t></w:r></w:p>"#.to_owned();
    let (_temp, path) = fixture(&document_parts(&body_document(
        &[heading, paragraph("", "body text")].concat(),
    )));
    let report = read_docx(&path).expect("imports");
    let blocks: Vec<_> = report
        .document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .collect();
    assert_eq!(blocks.len(), 1);
    match blocks[0] {
        DocumentBlock::Paragraph(joined) => {
            assert_eq!(joined.style.heading, None);
            assert_eq!(
                joined
                    .runs
                    .iter()
                    .map(|run| run.text.as_str())
                    .collect::<String>(),
                "Title body text"
            );
        }
        other => panic!("expected a paragraph, got {other:?}"),
    }
}

#[test]
fn a_deleted_paragraph_mark_is_not_joined_across_a_table_or_the_end_of_the_document() {
    let table = "<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
    let body = [
        paragraph(MARK_DELETED, "Before table"),
        table.to_owned(),
        paragraph("", "Between"),
        paragraph(MARK_DELETED, "Last"),
    ]
    .concat();
    let (texts, constructs) = body_paragraph_texts(&body);
    assert_eq!(texts, ["Before table", "Between", "Last"]);
    assert_eq!(constructs, ["tracked changes"]);
}

#[test]
fn a_deleted_paragraph_mark_joins_inside_a_table_cell_but_not_past_its_end() {
    let cell = format!(
        "<w:tc>{}{}{}</w:tc>",
        paragraph(MARK_DELETED, "a "),
        paragraph("", "b"),
        paragraph(MARK_DELETED, "c")
    );
    let body = format!(
        "<w:tbl><w:tr>{cell}<w:tc><w:p><w:r><w:t>next</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"
    );
    let (_temp, path) = fixture(&document_parts(&body_document(&body)));
    let report = read_docx(&path).expect("imports");
    let cells: Vec<Vec<String>> = report
        .document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Table(table) => Some(table),
            _ => None,
        })
        .flat_map(|table| &table.rows)
        .flat_map(|row| &row.cells)
        .map(|cell| {
            cell.paragraphs
                .iter()
                .map(|paragraph| paragraph.runs.iter().map(|run| run.text.as_str()).collect())
                .collect()
        })
        .collect();
    assert_eq!(cells, [vec!["a b", "c"], vec!["next"]]);
}

const CHAIN_LENGTH: usize = 60_000;

fn deleted_mark_chain() -> String {
    paragraph(MARK_DELETED, "x").repeat(CHAIN_LENGTH)
}

fn assert_joined_within_deadline(parts: &Parts, expected_runs: usize) {
    let (_temp, path) = fixture(parts);
    let started = std::time::Instant::now();
    let report = read_docx(&path).expect("a long chain of deleted paragraph marks imports");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "joining {CHAIN_LENGTH} paragraphs took {:?}",
        started.elapsed()
    );
    let longest = report
        .document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some(paragraph.runs.len()),
            DocumentBlock::Table(table) => table
                .rows
                .iter()
                .flat_map(|row| &row.cells)
                .flat_map(|cell| &cell.paragraphs)
                .map(|paragraph| paragraph.runs.len())
                .max(),
            _ => None,
        })
        .max();
    assert_eq!(longest, Some(expected_runs));
}

#[test]
fn a_long_chain_of_deleted_paragraph_marks_joins_in_linear_time_in_the_body() {
    let chain = deleted_mark_chain() + &paragraph("", "end");
    assert_joined_within_deadline(&document_parts(&body_document(&chain)), CHAIN_LENGTH + 1);
}

#[test]
fn a_long_chain_of_deleted_paragraph_marks_joins_in_linear_time_in_a_table_cell() {
    let cell = deleted_mark_chain() + &paragraph("", "end");
    let body = format!("<w:tbl><w:tr><w:tc>{cell}</w:tc></w:tr></w:tbl>");
    assert_joined_within_deadline(&document_parts(&body_document(&body)), CHAIN_LENGTH + 1);
}

#[test]
fn a_long_chain_of_deleted_paragraph_marks_joins_in_linear_time_in_a_header() {
    let chain = deleted_mark_chain() + &paragraph("", "end");
    let header = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#
        .to_owned()
        + &chain
        + "</w:hdr>";
    let parts = Parts {
        header,
        ..Parts::default()
    };
    let (_temp, path) = fixture(&parts);
    let started = std::time::Instant::now();
    let report = read_docx(&path).expect("a long chain of deleted paragraph marks imports");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "joining {CHAIN_LENGTH} header paragraphs took {:?}",
        started.elapsed()
    );
    let longest = report
        .document
        .header_footers
        .values()
        .map(|part| part.paragraphs[0].runs.len())
        .max();
    assert_eq!(longest, Some(CHAIN_LENGTH + 1));
}
