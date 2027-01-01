use crate::common::{to_markdown, to_plain_text};
use crate::docx_import_support::{fixture, Parts, DOCUMENT_RELS};
use std::fs;
use std::path::PathBuf;

use iqleb_core::rich_content::{
    read_docx, write_docx, Diagnostic, DiagnosticCode, DocumentBlock, Paragraph,
};
use tempfile::TempDir;

const UNSAFE_RELATIONSHIP: &str = r#"<Relationship Id="rScript" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" TargetMode="External" Target="javascript:alert(1)"/></Relationships>"#;

fn docx(body: &str) -> (TempDir, PathBuf) {
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>{body}<w:sectPr/></w:body></w:document>"#
    );
    let document_rels = DOCUMENT_RELS
        .lines()
        .filter(|line| !line.contains("rImage"))
        .collect::<Vec<_>>()
        .join("\n")
        .replace("</Relationships>", UNSAFE_RELATIONSHIP);
    fixture(&Parts {
        document,
        document_rels,
        with_image: false,
        ..Parts::default()
    })
}

fn field(instruction: &str, text: &str) -> String {
    let instruction = instruction.replace('"', "&quot;");
    format!(
        r#"<w:p><w:fldSimple w:instr="{instruction}"><w:r><w:t>{text}</w:t></w:r></w:fldSimple></w:p>"#
    )
}

fn link(relationship: &str, text: &str) -> String {
    format!(
        r#"<w:p><w:hyperlink r:id="{relationship}"><w:r><w:t>{text}</w:t></w:r></w:hyperlink></w:p>"#
    )
}

fn paragraphs(blocks: &[DocumentBlock]) -> Vec<&Paragraph> {
    blocks
        .iter()
        .flat_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => vec![paragraph],
            DocumentBlock::Table(table) => table
                .rows
                .iter()
                .flat_map(|row| &row.cells)
                .flat_map(|cell| &cell.paragraphs)
                .collect(),
            _ => Vec::new(),
        })
        .collect()
}

fn links(body: &str) -> (Vec<(String, Option<String>)>, Vec<Diagnostic>) {
    let (_temp, path) = docx(body);
    let report = read_docx(&path).expect("DOCX imports");
    let runs = report
        .document
        .sections
        .iter()
        .flat_map(|section| paragraphs(&section.blocks))
        .flat_map(|paragraph| &paragraph.runs)
        .map(|run| {
            (
                run.text.clone(),
                run.link.as_ref().map(|link| link.target.clone()),
            )
        })
        .collect();
    (runs, report.document.diagnostics)
}

fn markdown(body: &str) -> String {
    let (temp, path) = docx(body);
    let output = temp.path().join("field.md");
    to_markdown(&path, &output).expect("DOCX markdown conversion");
    fs::read_to_string(output).expect("read Markdown")
}

fn target(instruction: &str) -> Option<String> {
    let (runs, _) = links(&field(instruction, "text"));
    assert_eq!(runs.len(), 1, "{runs:?}");
    runs[0].1.clone()
}

fn constructs(diagnostics: &[Diagnostic]) -> Vec<&str> {
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.construct.as_str())
        .collect()
}

#[test]
fn the_issue_document_becomes_a_markdown_link() {
    let body = format!(
        "{}{}",
        "<w:p><w:r><w:t>See the docs: </w:t></w:r></w:p>",
        field(r#" HYPERLINK "https://example.com/docs" "#, "Iqleb docs")
    );
    let markdown = markdown(&body);
    assert!(
        markdown.contains("[Iqleb docs](<https://example.com/docs>)"),
        "{markdown}"
    );
}

#[test]
fn the_issue_document_keeps_its_link_through_a_docx_round_trip() {
    let (temp, path) = docx(&field(
        r#" HYPERLINK "https://example.com/docs" "#,
        "Iqleb docs",
    ));
    let report = read_docx(&path).expect("DOCX imports");
    let output = temp.path().join("round-trip.docx");
    write_docx(&report.document, &output).expect("DOCX writes");
    let reopened = read_docx(&output).expect("round trip reopens");
    let targets = reopened
        .document
        .sections
        .iter()
        .flat_map(|section| paragraphs(&section.blocks))
        .flat_map(|paragraph| &paragraph.runs)
        .filter_map(|run| run.link.as_ref().map(|link| link.target.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(targets, ["https://example.com/docs"]);
}

#[test]
fn https_and_mailto_targets_are_kept() {
    assert_eq!(
        target(r#"HYPERLINK "https://example.com/a?q=1#top""#).as_deref(),
        Some("https://example.com/a?q=1#top")
    );
    assert_eq!(
        target(r#"HYPERLINK "http://example.com""#).as_deref(),
        Some("http://example.com")
    );
    assert_eq!(
        target(r#"HYPERLINK "mailto:reader@example.com""#).as_deref(),
        Some("mailto:reader@example.com")
    );
}

#[test]
fn the_keyword_is_case_insensitive_and_whitespace_is_free() {
    for instruction in [
        r#"hyperlink "https://example.com""#,
        r#"  Hyperlink   "https://example.com"   "#,
        "\tHYPERLINK\t\"https://example.com\"\n",
    ] {
        assert_eq!(
            target(instruction).as_deref(),
            Some("https://example.com"),
            "{instruction:?}"
        );
    }
}

#[test]
fn an_unsafe_target_keeps_the_text_and_warns_like_a_hyperlink_element() {
    for unsafe_target in [
        "javascript:alert(1)",
        "ftp://example.com/a",
        "https://user@example.com/",
        "file:///etc/passwd",
        "docs/page.html",
        r"\\server\share\a.docx",
    ] {
        let instruction = format!(r#"HYPERLINK "{unsafe_target}""#);
        let (runs, diagnostics) = links(&field(&instruction, "text"));
        assert_eq!(runs, [("text".to_owned(), None)], "{unsafe_target}");
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic.code
                == DiagnosticCode::ExternalResource
                && diagnostic.construct == "unsafe hyperlink target"),
            "{unsafe_target}: {:?}",
            constructs(&diagnostics)
        );
    }
    let (twin, twin_diagnostics) = links(&link("rScript", "text"));
    assert_eq!(twin, [("text".to_owned(), None)]);
    assert!(constructs(&twin_diagnostics).contains(&"unsafe hyperlink target"));
}

#[test]
fn a_local_switch_makes_a_same_document_link() {
    assert_eq!(
        target(r#"HYPERLINK \l "Chapter_1""#).as_deref(),
        Some("#Chapter_1")
    );
    let (_, diagnostics) = links(&field(r#"HYPERLINK \l "Chapter_1""#, "text"));
    assert!(
        !constructs(&diagnostics).contains(&"unsafe hyperlink target"),
        "{:?}",
        constructs(&diagnostics)
    );
    assert_eq!(
        target(r#"HYPERLINK \l "absent_bookmark""#).as_deref(),
        Some("#absent_bookmark")
    );
}

#[test]
fn a_target_with_a_local_switch_keeps_the_fragment() {
    assert_eq!(
        target(r#"HYPERLINK "https://example.com/a" \l "part2""#).as_deref(),
        Some("https://example.com/a#part2")
    );
}

#[test]
fn the_tip_frame_and_flag_switches_are_ignored_without_a_warning() {
    for instruction in [
        r#"HYPERLINK "https://example.com" \o "Tooltip text""#,
        r#"HYPERLINK "https://example.com" \t "_blank""#,
        r#"HYPERLINK "https://example.com" \m"#,
        r#"HYPERLINK "https://example.com" \n"#,
        r#"HYPERLINK "https://example.com" \o "tip" \t "_top" \m \n"#,
        r#"HYPERLINK \o "tip" "https://example.com""#,
    ] {
        let (runs, diagnostics) = links(&field(instruction, "text"));
        assert_eq!(
            runs,
            [("text".to_owned(), Some("https://example.com".to_owned()))],
            "{instruction}"
        );
        assert!(constructs(&diagnostics).is_empty(), "{instruction}");
    }
}

#[test]
fn an_unparsable_hyperlink_instruction_keeps_the_text_and_names_the_instruction() {
    for instruction in [
        "HYPERLINK",
        r#"HYPERLINK """#,
        "HYPERLINK https://example.com",
        r#"HYPERLINK "https://example.com"#,
        r#"HYPERLINK \l"#,
        r#"HYPERLINK \l """#,
        r#"HYPERLINK \o "tip""#,
    ] {
        let (runs, diagnostics) = links(&field(instruction, "text"));
        assert_eq!(runs, [("text".to_owned(), None)], "{instruction}");
        assert!(
            diagnostics.iter().any(|diagnostic| {
                diagnostic.code == DiagnosticCode::ExternalResource
                    && diagnostic.message.contains(instruction)
            }),
            "{instruction}: {diagnostics:?}"
        );
    }
}

#[test]
fn other_instructions_stay_plain_text_without_a_warning() {
    let body = format!(
        "{}{}{}{}",
        field("PAGE", "5"),
        field(r"REF _Ref1 \h", "Section 2"),
        field(r"HYPERLINKED", "word"),
        field(r#"DATE \@ "d MMMM yyyy""#, "1 May 2026")
    );
    let (runs, diagnostics) = links(&body);
    assert_eq!(
        runs.iter()
            .map(|(_, link)| link.is_some())
            .collect::<Vec<_>>(),
        [false; 4]
    );
    assert!(constructs(&diagnostics).is_empty());
}

#[test]
fn field_runs_keep_their_formatting_and_the_link() {
    let body = r#"<w:p><w:fldSimple w:instr="HYPERLINK &quot;https://example.com&quot;"><w:r><w:rPr><w:b/></w:rPr><w:t>bold</w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>italic</w:t></w:r></w:fldSimple></w:p>"#;
    let markdown = markdown(body);
    assert!(
        markdown.contains("[**bold**](<https://example.com>)[*italic*](<https://example.com>)"),
        "{markdown}"
    );
}

#[test]
fn a_field_in_a_table_cell_a_heading_and_a_list_item_is_a_link() {
    let field_run = r#"<w:fldSimple w:instr="HYPERLINK &quot;https://example.com&quot;"><w:r><w:t>here</w:t></w:r></w:fldSimple>"#;
    let body = format!(
        r#"<w:tbl><w:tr><w:tc><w:p>{field_run}</w:p></w:tc></w:tr></w:tbl><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr>{field_run}</w:p><w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr>{field_run}</w:p>"#
    );
    let (runs, _) = links(&body);
    assert_eq!(runs.len(), 3, "{runs:?}");
    assert!(runs
        .iter()
        .all(|(_, link)| link.as_deref() == Some("https://example.com")));
}

#[test]
fn a_field_inside_a_hyperlink_element_keeps_the_outer_link() {
    let body = r#"<w:p><w:hyperlink r:id="rHttps"><w:fldSimple w:instr="HYPERLINK &quot;https://example.com/inner&quot;"><w:r><w:t>both</w:t></w:r></w:fldSimple></w:hyperlink></w:p>"#;
    let (runs, diagnostics) = links(body);
    assert_eq!(
        runs,
        [(
            "both".to_owned(),
            Some("https://example.invalid/report?q=1#top".to_owned())
        )]
    );
    assert!(constructs(&diagnostics).is_empty());
}

#[test]
fn a_field_link_equals_the_hyperlink_element_with_the_same_target() {
    let (field_runs, _) = links(&field(
        r#"HYPERLINK "https://example.invalid/report?q=1#top""#,
        "x",
    ));
    let (element_runs, _) = links(&link("rHttps", "x"));
    assert_eq!(field_runs, element_runs);
}

#[test]
fn switch_letters_are_matched_in_either_case() {
    assert_eq!(target(r#"HYPERLINK \L "frag""#).as_deref(), Some("#frag"));
    assert_eq!(
        target(r#"HYPERLINK "https://example.com/a" \L "p""#).as_deref(),
        Some("https://example.com/a#p")
    );
    for instruction in [
        r#"HYPERLINK \O "tip" "https://example.com""#,
        r#"HYPERLINK \T "frame" "https://example.com""#,
    ] {
        assert_eq!(
            target(instruction).as_deref(),
            Some("https://example.com"),
            "{instruction}"
        );
    }
}

#[test]
fn the_first_quoted_string_is_the_target() {
    assert_eq!(
        target(r#"HYPERLINK "https://example.com/first" "https://example.com/second""#).as_deref(),
        Some("https://example.com/first")
    );
}

#[test]
fn the_instruction_in_a_warning_is_cut_at_120_characters() {
    let instruction = format!("HYPERLINK {}", "x".repeat(200));
    let (_, diagnostics) = links(&field(&instruction, "text"));
    let shown = instruction.chars().take(120).collect::<String>();
    let message = &diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == DiagnosticCode::ExternalResource)
        .expect("warning")
        .message;
    assert!(message.contains(&format!("\"{shown}\"")), "{message}");
    assert!(!message.contains(&format!("{shown}x")), "{message}");
}

#[test]
fn control_characters_in_the_instruction_are_blanked_in_the_warning() {
    let (_, diagnostics) = links(&field("HYPERLINK&#9;a&#10;b&#x7F;c&#x85;d", "text"));
    let message = &diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == DiagnosticCode::ExternalResource)
        .expect("warning")
        .message;
    assert!(message.contains("a b c d"), "{message}");
    assert!(!message.chars().any(char::is_control), "{message:?}");
}

fn plain_text(body: &str) -> String {
    let (temp, path) = docx(body);
    let output = temp.path().join("field.txt");
    to_plain_text(&path, &output).expect("DOCX plain-text conversion");
    fs::read_to_string(output).expect("read plain text")
}

#[test]
fn a_hyperlink_element_inside_a_hyperlink_field_keeps_its_runs_and_its_own_link() {
    let body = r##"<w:p><w:fldSimple w:instr="HYPERLINK &quot;https://example.com/&quot;"><w:r><w:t>before</w:t></w:r><w:hyperlink w:anchor="bm2"><w:r><w:t>anchored</w:t></w:r></w:hyperlink><w:r><w:t>after</w:t></w:r></w:fldSimple></w:p>"##;
    let (runs, diagnostics) = links(body);
    assert_eq!(
        runs,
        [
            ("before".to_owned(), Some("https://example.com/".to_owned())),
            ("anchored".to_owned(), Some("#bm2".to_owned())),
            ("after".to_owned(), Some("https://example.com/".to_owned())),
        ]
    );
    assert!(constructs(&diagnostics).is_empty());
}

#[test]
fn a_hyperlink_field_loses_no_word_of_its_children() {
    let children = [
        r#"<w:r><w:t>plainword</w:t></w:r>"#,
        r#"<w:ins w:id="1" w:author="A"><w:r><w:t>insertedword</w:t></w:r></w:ins>"#,
        r#"<w:smartTag w:uri="u" w:element="e"><w:r><w:t>taggedword</w:t></w:r></w:smartTag>"#,
        r#"<w:sdt><w:sdtContent><w:r><w:t>controlword</w:t></w:r></w:sdtContent></w:sdt>"#,
        r#"<w:bookmarkStart w:id="2" w:name="b"/><w:r><w:t>markedword</w:t></w:r><w:bookmarkEnd w:id="2"/>"#,
        r#"<w:hyperlink w:anchor="bm2"><w:r><w:t>anchoredword</w:t></w:r></w:hyperlink>"#,
        r#"<w:fldSimple w:instr="PAGE"><w:r><w:t>nestedword</w:t></w:r></w:fldSimple>"#,
        r#"<w:r><w:t>tabbed</w:t><w:tab/><w:t>word</w:t></w:r>"#,
    ];
    let paragraph = |instruction: &str| {
        let instruction = instruction.replace('"', "&quot;");
        format!(
            r#"<w:p><w:fldSimple w:instr="{instruction}">{}</w:fldSimple></w:p>"#,
            children.concat()
        )
    };
    let reference = plain_text(&paragraph("PAGE"));
    let with_link = plain_text(&paragraph(r#"HYPERLINK "https://example.com/""#));
    for word in reference.split_whitespace() {
        assert!(with_link.contains(word), "{word}: {with_link}");
    }
    assert!(reference.contains("anchoredword"), "{reference}");
}

type Shape = Vec<Vec<(String, Option<String>)>>;

fn shape(body: &str) -> Shape {
    let (_temp, path) = docx(body);
    let report = read_docx(&path).expect("DOCX imports");
    report
        .document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => paragraph
                .runs
                .iter()
                .map(|run| {
                    (
                        run.text.clone(),
                        run.link.as_ref().map(|link| link.target.clone()),
                    )
                })
                .collect(),
            _ => vec![("<non-paragraph block>".to_owned(), None)],
        })
        .collect()
}

#[test]
fn a_page_break_in_a_hyperlink_nested_in_a_field_splits_the_paragraph_like_a_plain_hyperlink() {
    let inner =
        r#"<w:r><w:t>one</w:t></w:r><w:r><w:br w:type="page"/></w:r><w:r><w:t>two</w:t></w:r>"#;
    let field = shape(&format!(
        r##"<w:p><w:fldSimple w:instr="HYPERLINK &quot;https://example.com/&quot;"><w:hyperlink w:anchor="a">{inner}</w:hyperlink><w:r><w:t>tail</w:t></w:r></w:fldSimple></w:p>"##
    ));
    let plain = shape(&format!(
        r##"<w:p><w:hyperlink w:anchor="a">{inner}</w:hyperlink><w:r><w:t>tail</w:t></w:r></w:p>"##
    ));
    assert!(plain.len() >= 3, "{plain:?}");
    let texts = |shape: &Shape| {
        shape
            .iter()
            .map(|block| block.iter().map(|run| run.0.clone()).collect::<Vec<_>>())
            .collect::<Vec<_>>()
    };
    assert_eq!(texts(&field), texts(&plain));
    let anchor = Some("#a".to_owned());
    let outer = Some("https://example.com/".to_owned());
    assert_eq!(
        field.first().expect("first block"),
        &[("one".to_owned(), anchor.clone())]
    );
    let last = field.last().expect("last block");
    assert_eq!(
        last,
        &[
            (String::new(), anchor.clone()),
            ("two".to_owned(), anchor),
            ("tail".to_owned(), outer)
        ]
    );
}
