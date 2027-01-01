use super::support::*;
use crate::common;
use crate::common::to_markdown;
use iqleb_core::rich_content::{DiagnosticAction, FidelityImpact};
use std::fs;

#[test]
fn pictures_beyond_the_media_budget_do_not_block_markdown() {
    let temp = tempfile::tempdir().expect("fixture directory");
    let input = common::photo_docx::write_photo_report(temp.path());
    let output = temp.path().join("photos.md");

    to_markdown(&input, &output).expect("DOCX markdown conversion");

    assert!(fs::read_to_string(&output)
        .expect("read output markdown")
        .contains("Photo report"));
}

fn spaced_run(text: &str) -> String {
    format!(r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

fn picture_markdown(body: &str) -> (String, usize) {
    let head = &DOCUMENT[..DOCUMENT.find("<w:body>").unwrap()];
    let document = format!("{head}<w:body>{body}</w:body></w:document>");
    let (temp, input) = fixture_with_parts(&Parts {
        document,
        ..Parts::default()
    });
    let output = temp.path().join("pictures.md");
    let report = to_markdown(&input, &output).expect("DOCX Markdown");
    let warnings = report
        .document
        .expect("document report")
        .diagnostics
        .iter()
        .filter(|d| {
            d.construct == "image block"
                && d.action == DiagnosticAction::Omitted
                && d.fidelity_impact == FidelityImpact::PartialContent
        })
        .count();
    (fs::read_to_string(output).unwrap(), warnings)
}

#[test]
fn a_picture_inside_a_sentence_keeps_one_paragraph_without_an_escaped_space() {
    let body = format!(
        "<w:p>{}{}{}</w:p>",
        spaced_run("Open the settings by clicking the "),
        drawing("gear icon"),
        spaced_run(" icon, then press Save.")
    );
    let (markdown, warnings) = picture_markdown(&body);
    assert_eq!(
        markdown,
        "Open the settings by clicking the icon, then press Save.\n"
    );
    assert_eq!(warnings, 1);
}

#[test]
fn pictures_at_the_ends_and_in_pairs_keep_one_paragraph_in_order() {
    let ends = format!(
        "<w:p>{}{}{}</w:p>",
        drawing("Start"),
        spaced_run(" middle "),
        drawing("End")
    );
    assert_eq!(picture_markdown(&ends), ("middle\n".to_owned(), 1));
    let pair = format!(
        "<w:p>{}{}{}{}{}</w:p>",
        spaced_run("a "),
        drawing("One"),
        spaced_run(" and "),
        drawing("Two"),
        spaced_run(" b")
    );
    assert_eq!(picture_markdown(&pair), ("a and b\n".to_owned(), 1));
    let tight = format!(
        "<w:p>{}{}{}{}</w:p>",
        spaced_run("x"),
        drawing("One"),
        drawing("Two"),
        spaced_run("y")
    );
    assert_eq!(picture_markdown(&tight), ("xy\n".to_owned(), 1));
}

#[test]
fn a_single_space_beside_a_dropped_picture_is_kept() {
    for (before, after) in [("a", " b"), ("a ", "b"), ("a", "b")] {
        let body = format!(
            "<w:p>{}{}{}</w:p>",
            spaced_run(before),
            drawing("Gap"),
            spaced_run(after)
        );
        let expected = if before == "a" && after == "b" {
            "ab\n"
        } else {
            "a b\n"
        };
        assert_eq!(picture_markdown(&body), (expected.to_owned(), 1));
    }
}

#[test]
fn only_the_spaces_beside_a_dropped_picture_collapse() {
    let body = format!(
        "<w:p>{}{}{}</w:p>",
        spaced_run("a  b\u{a0}"),
        drawing("Gap"),
        spaced_run("\u{a0}c  d\te")
    );
    assert_eq!(
        picture_markdown(&body),
        ("a  b\u{a0}\u{a0}c  d\te\n".to_owned(), 1)
    );
}

#[test]
fn a_picture_in_a_hyperlink_or_a_bold_run_keeps_one_paragraph() {
    let linked = format!(
        r#"<w:p>{}<w:hyperlink r:id="rHttps"><w:r><w:t xml:space="preserve">see </w:t></w:r>{}<w:r><w:t xml:space="preserve"> here</w:t></w:r></w:hyperlink>{}</w:p>"#,
        spaced_run("Go "),
        drawing("Linked"),
        spaced_run(" now.")
    );
    assert_eq!(
        picture_markdown(&linked),
        (
            "Go [see here](<https://example.invalid/report?q=1#top>) now.\n".to_owned(),
            1
        )
    );
    let bold = format!(
        "<w:p>{}<w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">bold </w:t></w:r>{}<w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\"> text</w:t></w:r>{}</w:p>",
        spaced_run("Some "),
        drawing("Strong"),
        spaced_run(" end")
    );
    assert_eq!(
        picture_markdown(&bold),
        ("Some **bold text** end\n".to_owned(), 1)
    );
}

#[test]
fn picture_only_paragraphs_and_page_breaks_keep_their_markdown() {
    let alone = format!(
        "<w:p>{}</w:p><w:p>{}</w:p>",
        drawing("Alone"),
        spaced_run("Next")
    );
    assert_eq!(picture_markdown(&alone), ("Next\n".to_owned(), 1));
    let page_break = r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#;
    let neighbours = format!(
        "<w:p>{}</w:p>{page_break}<w:p>{}</w:p>",
        drawing("Lead"),
        spaced_run("After")
    );
    let (markdown, warnings) = picture_markdown(&neighbours);
    assert_eq!(warnings, 1);
    assert!(markdown.contains("After"));
}

#[test]
fn an_inline_picture_next_to_an_anchored_picture_without_text_keeps_its_warning() {
    let before = format!(
        "<w:p>{}{}{}</w:p>",
        drawing("A"),
        anchored("B"),
        spaced_run("text")
    );
    assert_eq!(picture_markdown(&before), ("text\n".to_owned(), 1));
    let after = format!(
        "<w:p>{}{}{}</w:p>",
        spaced_run("text"),
        anchored("B"),
        drawing("A")
    );
    assert_eq!(picture_markdown(&after), ("text\n".to_owned(), 1));
}

#[test]
fn a_space_after_a_hard_break_beside_a_dropped_picture_is_not_escaped() {
    let body = format!(
        "<w:p>{}<w:r><w:br/></w:r>{}{}</w:p>",
        spaced_run("line one"),
        drawing("Gap"),
        spaced_run(" line two")
    );
    assert_eq!(
        picture_markdown(&body),
        ("line one\\\nline two\n".to_owned(), 1)
    );
}

#[test]
fn a_picture_in_the_same_run_at_the_end_of_a_sentence_keeps_the_text() {
    let body = format!(
        r#"<w:p><w:r><w:t xml:space="preserve">sentence ends with </w:t>{}</w:r></w:p>"#,
        drawing("x").replace("<w:r>", "").replace("</w:r>", "")
    );
    assert_eq!(
        picture_markdown(&body),
        ("sentence ends with\n".to_owned(), 1)
    );
}
