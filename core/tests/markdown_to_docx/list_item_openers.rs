use super::support::*;
use crate::common::rich::docx_part_of_markdown;
use iqleb_core::rich_content::{read_markdown, DocumentBlock};

#[derive(Clone, Copy)]
enum Opener {
    Html,
    Rule,
    Callout,
}

impl Opener {
    fn source(self, indent: &str) -> String {
        match self {
            Opener::Html => "<div>x</div>".to_owned(),
            Opener::Rule => "***".to_owned(),
            Opener::Callout => format!("> [!NOTE]\n{indent}> text"),
        }
    }

    fn rows(self, level: usize, number: Option<u32>) -> Vec<String> {
        let marked = |text: &str| format!("L{level} {} {text}", number_text(number));
        match self {
            Opener::Html => vec![marked("x")],
            Opener::Rule => vec![marked("")],
            Opener::Callout => vec![marked("Note:"), "P text".to_owned()],
        }
    }
}

fn number_text(number: Option<u32>) -> String {
    number.map_or("-".to_owned(), |number| number.to_string())
}

fn marker(ordered: bool, number: u32) -> String {
    if ordered {
        format!("{number}.")
    } else {
        "-".to_owned()
    }
}

fn build(ordered: bool, depth: usize, position: usize, opener: Opener) -> (String, Vec<String>) {
    let mut markdown = String::new();
    let mut expected = Vec::new();
    for level in 0..depth {
        let indent = " ".repeat(level * 4);
        markdown.push_str(&format!("{indent}{} lead{level}\n", marker(ordered, 1)));
        expected.push(format!(
            "L{level} {} lead{level}",
            number_text(ordered.then_some(1))
        ));
    }
    let level = depth - 1;
    let indent = " ".repeat(level * 4 + 4);
    let item_indent = " ".repeat(level * 4 + 4 + if ordered { 3 } else { 2 });
    for index in 0..3u32 {
        let number = index + 1;
        let prefix = format!("{indent}{} ", marker(ordered, number));
        let continuation = if ordered {
            item_indent.clone()
        } else {
            format!("{indent}  ")
        };
        if index as usize == position {
            markdown.push_str(&format!("{prefix}{}\n", opener.source(&continuation)));
            expected.extend(opener.rows(level + 1, ordered.then_some(number)));
        } else {
            markdown.push_str(&format!("{prefix}t{number}\n"));
            expected.push(format!(
                "L{} {} t{number}",
                level + 1,
                number_text(ordered.then_some(number))
            ));
        }
    }
    (markdown, expected)
}

fn outline(document: &iqleb_core::rich_content::Document) -> Vec<String> {
    document.sections[0]
        .blocks
        .iter()
        .map(|block| {
            let DocumentBlock::Paragraph(paragraph) = block else {
                return "other".to_owned();
            };
            let text = paragraph_text(block);
            match &paragraph.list {
                Some(item) => format!("L{} {} {text}", item.level, number_text(item.number)),
                None => format!("P {text}"),
            }
        })
        .collect()
}

fn document_xml(markdown: &str) -> String {
    docx_part_of_markdown(markdown, "word/document.xml")
}

fn assert_marker_kept(opener: Opener) {
    for ordered in [false, true] {
        for depth in 1..=3 {
            for position in 0..3 {
                let (markdown, expected) = build(ordered, depth, position, opener);
                let name = format!("{markdown:?}");
                let reopened = markdown_to_docx_document("openers", &markdown);
                assert_eq!(outline(&reopened), expected, "{name}");
                let diagnostics = read_markdown(&markdown).expect("read").document.diagnostics;
                assert!(diagnostics.iter().all(|d| d.construct != "list"), "{name}");
            }
        }
    }
}

#[test]
fn an_html_block_keeps_the_item_marker_as_first_middle_and_last_item_at_depths_one_to_three() {
    assert_marker_kept(Opener::Html);
}

#[test]
fn a_thematic_break_keeps_the_item_marker_as_first_middle_and_last_item_at_depths_one_to_three() {
    assert_marker_kept(Opener::Rule);
}

#[test]
fn a_callout_keeps_the_item_marker_as_first_middle_and_last_item_at_depths_one_to_three() {
    assert_marker_kept(Opener::Callout);
}

#[test]
fn issue_reproductions_write_one_numbered_paragraph_per_opener() {
    for (markdown, numbered) in [
        ("- <div>x</div>\n- next\n", 2),
        ("* ---\n* next\n", 2),
        ("- ***\n- next\n", 2),
        ("1. ---\n2. next\n", 2),
        ("- > [!NOTE]\n  > text\n- next\n", 2),
        ("1. <div>x</div>\n2. next\n", 2),
    ] {
        let xml = document_xml(markdown);
        assert_eq!(xml.matches("<w:numPr>").count(), numbered, "{markdown:?}");
    }
}

#[test]
fn a_multi_paragraph_html_block_marks_only_its_first_paragraph() {
    let document = markdown_to_docx_document("html_two", "- <p>one</p>\n  <p>two</p>\n- next\n");
    assert_eq!(outline(&document), ["L0 - one", "P two", "L0 - next"]);
}

#[test]
fn a_preformatted_html_block_keeps_the_marker_on_its_code_paragraph() {
    let document = markdown_to_docx_document("html_pre", "1. <pre>a\n   b</pre>\n2. next\n");
    assert_eq!(outline(&document)[0], "L0 1 a\nb");
    assert_eq!(outline(&document)[1], "L0 2 next");
}

#[test]
fn a_text_less_html_block_keeps_the_item_marker_without_a_list_warning() {
    for (markdown, expected) in [
        ("- <!-- note -->\n- next\n", vec!["L0 - ", "L0 - next"]),
        (
            "1. <img src=\"a.png\">\n2. next\n",
            vec!["L0 1 ", "L0 2 next"],
        ),
        (
            "- <div></div>\n\n  text\n- next\n",
            vec!["L0 - ", "P text", "L0 - next"],
        ),
        (
            "- <!-- note -->\n  text\n- next\n",
            vec!["L0 - ", "P text", "L0 - next"],
        ),
        (
            "1. a\n2. <!-- c -->\n3. b\n",
            vec!["L0 1 a", "L0 2 ", "L0 3 b"],
        ),
        (
            "- a\n  - <!-- c -->\n  - b\n",
            vec!["L0 - a", "L1 - ", "L1 - b"],
        ),
    ] {
        let diagnostics = read_markdown(markdown).unwrap().document.diagnostics;
        assert!(
            diagnostics.iter().all(|d| d.construct != "list"),
            "{markdown:?}"
        );
        let reopened = markdown_to_docx_document("text_less_html", markdown);
        assert_eq!(outline(&reopened), expected, "{markdown:?}");
    }
}

#[test]
fn a_rule_after_item_text_adds_no_empty_marked_paragraph() {
    let document = markdown_to_docx_document("rule_after", "- a\n  ***\n  b\n- c\n");
    assert_eq!(outline(&document), ["L0 - a", "P b", "L0 - c"]);
}

#[test]
fn a_callout_after_item_text_leaves_the_item_marker_on_the_text() {
    let document = markdown_to_docx_document("callout_after", "- a\n  > [!TIP]\n  > b\n- c\n");
    assert_eq!(outline(&document), ["L0 - a", "P Tip:", "P b", "L0 - c"]);
}

#[test]
fn a_page_break_marker_opening_an_item_still_reports_the_lost_marker() {
    let document = read_markdown("- <!-- iqleb:page-break -->\n- b\n")
        .unwrap()
        .document;
    let lost = document
        .diagnostics
        .iter()
        .filter(|d| d.construct == "list")
        .count();
    assert_eq!(lost, 1);
}
