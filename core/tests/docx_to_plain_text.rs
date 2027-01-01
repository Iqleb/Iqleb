use crate::common::to_plain_text;
use std::fs;
use std::path::PathBuf;

use crate::common;
use crate::docx_import_support::{self, document_parts, DOCUMENT};
use iqleb_core::rich_content::{DiagnosticAction, DiagnosticCode, FidelityImpact};
use iqleb_core::{
    convert_to_writer, ConvertOptions, DocumentConversionFidelity, IqlebError, OutputFormat,
};
use tempfile::TempDir;

const EXPECTED: &str = "R&D 🚀 مرحبا\n\nשלום\n\nHTTPS linkMail linkBookmark\n\n[image: Accessible chart]\n\nA1 | B1\nA2 | B2\n\nEnd of section one\n\nSection two inherits furniture\n";

fn fixture() -> (TempDir, PathBuf) {
    docx_import_support::fixture(&document_parts(DOCUMENT))
}

#[test]
fn api_extracts_headings_paragraphs_tables_and_unicode_rtl_text_deterministically() {
    let (_temp, input) = fixture();
    let output_dir = tempfile::tempdir().expect("output dir");
    let output = output_dir.path().join("representative.txt");

    let report = to_plain_text(&input, &output).expect("DOCX plain-text conversion");

    assert_eq!(fs::read_to_string(&output).unwrap(), EXPECTED);
    assert_eq!(report.rows, 0);
    assert_eq!(report.output_bytes, EXPECTED.len() as u64);
    let document = report.document.expect("document report");
    assert_eq!(document.pages, None);
    assert_eq!(document.fallback_pages, 0);
    assert_eq!(
        document.fidelity,
        DocumentConversionFidelity::PlainTextFlattened
    );
}

#[test]
fn headers_and_footers_are_explicitly_diagnosed_as_omitted() {
    let (_temp, input) = fixture();
    let output_dir = tempfile::tempdir().expect("output dir");
    let output = output_dir.path().join("representative.txt");

    let report = to_plain_text(&input, &output).expect("DOCX plain-text conversion");
    let diagnostics = report.document.expect("document report").diagnostics;

    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.code == DiagnosticCode::UnsupportedContent
            && diagnostic.construct == "headers and footers"
            && diagnostic.action == DiagnosticAction::Omitted
            && diagnostic.fidelity_impact == FidelityImpact::PartialContent
    }));
}

#[test]
fn import_warnings_for_unsupported_drawing_layout_and_tracked_changes_propagate() {
    let (_temp, input) = fixture();
    let output_dir = tempfile::tempdir().expect("output dir");
    let output = output_dir.path().join("representative.txt");

    let report = to_plain_text(&input, &output).expect("DOCX plain-text conversion");
    let document = report.document.expect("document report");
    let constructs: Vec<&str> = document
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.construct.as_str())
        .collect();

    assert!(constructs.contains(&"drawing layout"));
    assert!(constructs.contains(&"tracked changes"));
}

#[test]
fn file_and_stdout_routes_agree_byte_for_byte() {
    let (_temp, input) = fixture();
    let output_dir = tempfile::tempdir().expect("output dir");
    let output = output_dir.path().join("representative.txt");
    to_plain_text(&input, &output).expect("file route");

    let mut piped = Vec::new();
    let options = ConvertOptions {
        to: OutputFormat::PlainText,
        ..Default::default()
    };
    convert_to_writer(&input, &options, &mut piped, |_| {}).expect("stdout route");

    assert_eq!(fs::read(&output).unwrap(), piped);
}

#[test]
fn a_refused_docx_preserves_an_existing_destination() {
    let output_dir = tempfile::tempdir().expect("output dir");
    let input = output_dir.path().join("corrupt.docx");
    fs::write(&input, b"PK\x03\x04truncated").expect("write corrupt fixture");
    let output = output_dir.path().join("corrupt.txt");
    fs::write(&output, "old output").expect("seed existing destination");

    let error = to_plain_text(&input, &output).expect_err("a corrupt DOCX package must be refused");

    assert_eq!(error.kind(), "document-refused");
    assert!(matches!(
        error,
        IqlebError::DocumentRefused {
            code: "malformed",
            ..
        }
    ));
    assert_eq!(fs::read_to_string(&output).unwrap(), "old output");
}

#[test]
fn pictures_beyond_the_media_budget_do_not_block_plain_text() {
    let temp = tempfile::tempdir().expect("fixture directory");
    let input = common::photo_docx::write_photo_report(temp.path());
    let output = temp.path().join("photos.txt");

    to_plain_text(&input, &output).expect("DOCX plain-text conversion");

    let text = fs::read_to_string(&output).expect("read output text");
    assert!(text.starts_with("Photo report\n\n[image: Photo 0]\n\n"));
    assert_eq!(
        text.matches("[image: Photo ").count(),
        common::photo_docx::PHOTO_COUNT
    );
}

#[test]
fn image_captions_normalize_all_line_endings_to_lf() {
    let original = r#"descr="Accessible chart" title="Quarterly chart""#;
    for (attributes, caption) in [
        (r#"descr="left&#13;right""#, "left\nright"),
        (r#"descr="left&#13;&#10;right""#, "left\nright"),
        (r#"descr="left&#10;right""#, "left\nright"),
        (r#"descr="" title="left&#13;right""#, "left\nright"),
        (r#"descr="ordinary""#, "ordinary"),
    ] {
        let document = DOCUMENT.replace(original, attributes);
        let (_temp, input) = docx_import_support::fixture(&document_parts(&document));
        let output_dir = tempfile::tempdir().expect("output dir");
        let output = output_dir.path().join("captions.txt");

        to_plain_text(&input, &output).expect("DOCX plain-text conversion");

        let bytes = fs::read(&output).unwrap();
        assert!(!bytes.contains(&b'\r'), "{attributes}");
        let text = String::from_utf8(bytes).unwrap();
        assert!(
            text.contains(&format!("\n\n[image: {caption}]\n\n")),
            "{attributes}: {text:?}"
        );
    }
}

fn drawing(caption: &str) -> String {
    format!(
        r#"<w:drawing><wp:inline><wp:extent cx="914400" cy="914400"/><wp:docPr id="1" name="Picture" descr="{caption}"/><a:graphic><a:graphicData><a:blip r:embed="rImage"/></a:graphicData></a:graphic></wp:inline></w:drawing>"#
    )
}

fn text_run(text: &str) -> String {
    format!("<w:r><w:t>{text}</w:t></w:r>")
}

fn plain_text_routes(paragraph: &str) -> [String; 2] {
    let head = &DOCUMENT[..DOCUMENT.find("<w:body>").unwrap()];
    let document = format!("{head}<w:body><w:p>{paragraph}</w:p></w:body></w:document>");
    let (_temp, input) = docx_import_support::fixture(&document_parts(&document));
    let output_dir = tempfile::tempdir().expect("output dir");
    let output = output_dir.path().join("inline.txt");
    to_plain_text(&input, &output).expect("file route");
    let mut piped = Vec::new();
    let options = ConvertOptions {
        to: OutputFormat::PlainText,
        ..Default::default()
    };
    convert_to_writer(&input, &options, &mut piped, |_| {}).expect("stdout route");
    [
        fs::read_to_string(output).unwrap(),
        String::from_utf8(piped).unwrap(),
    ]
}

#[test]
fn inline_pictures_keep_their_position_between_text_runs() {
    let paragraph = format!(
        "{}<w:r>{}</w:r>{}",
        text_run("Before"),
        drawing("Accessible chart"),
        text_run("After")
    );
    for text in plain_text_routes(&paragraph) {
        assert_eq!(text, "Before[image: Accessible chart]After\n");
    }
}

#[test]
fn a_leading_inline_picture_stays_in_the_paragraph_text() {
    let paragraph = format!("<w:r>{}</w:r>{}", drawing("Lead"), text_run("After"));
    for text in plain_text_routes(&paragraph) {
        assert_eq!(text, "[image: Lead]After\n");
    }
}

#[test]
fn an_inline_picture_inside_a_text_run_stays_in_its_paragraph() {
    let paragraph = format!(
        "<w:r><w:t>Before</w:t>{}<w:t>After</w:t></w:r>",
        drawing("Middle")
    );
    for text in plain_text_routes(&paragraph) {
        assert_eq!(text, "Before[image: Middle]After\n");
    }
}

#[test]
fn multiple_inline_pictures_keep_run_order() {
    let paragraph = format!(
        "{}<w:r>{}{}</w:r>{}<w:r>{}</w:r>",
        text_run("One"),
        drawing("First"),
        drawing("Second"),
        text_run("Two"),
        drawing("Third")
    );
    for text in plain_text_routes(&paragraph) {
        assert_eq!(text, "One[image: First][image: Second]Two[image: Third]\n");
    }
}

fn spaced_run(text: &str) -> String {
    format!(r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

#[test]
fn a_picture_inside_a_sentence_keeps_the_sentence_in_one_paragraph() {
    let paragraph = format!(
        "{}<w:r>{}</w:r>{}",
        spaced_run("Open the settings by clicking the "),
        drawing("gear icon"),
        spaced_run(" icon, then press Save.")
    );
    for text in plain_text_routes(&paragraph) {
        assert_eq!(
            text,
            "Open the settings by clicking the [image: gear icon] icon, then press Save.\n"
        );
    }
}

#[test]
fn a_picture_at_either_end_of_a_sentence_and_two_pictures_keep_one_paragraph() {
    let ends = format!(
        "<w:r>{}</w:r>{}<w:r>{}</w:r>",
        drawing("Start"),
        spaced_run(" middle "),
        drawing("End")
    );
    for text in plain_text_routes(&ends) {
        assert_eq!(text, "[image: Start] middle [image: End]\n");
    }
    let pair = format!(
        "{}<w:r>{}</w:r>{}<w:r>{}</w:r>{}",
        spaced_run("a "),
        drawing("One"),
        spaced_run(" and "),
        drawing("Two"),
        spaced_run(" b")
    );
    for text in plain_text_routes(&pair) {
        assert_eq!(text, "a [image: One] and [image: Two] b\n");
    }
}

#[test]
fn a_picture_inside_a_hyperlink_or_a_bold_run_keeps_the_sentence_in_one_paragraph() {
    let linked = format!(
        r#"{}<w:hyperlink r:id="rHttps"><w:r><w:t>see </w:t>{}<w:t> here</w:t></w:r></w:hyperlink>{}"#,
        spaced_run("Go "),
        drawing("Linked"),
        spaced_run(" now.")
    );
    for text in plain_text_routes(&linked) {
        assert_eq!(text, "Go see [image: Linked] here now.\n");
    }
    let bold = format!(
        "{}<w:r><w:rPr><w:b/></w:rPr><w:t>bold </w:t>{}<w:t> text</w:t></w:r>{}",
        spaced_run("Some "),
        drawing("Strong"),
        spaced_run(" end")
    );
    for text in plain_text_routes(&bold) {
        assert_eq!(text, "Some bold [image: Strong] text end\n");
    }
}

#[test]
fn a_paragraph_that_holds_only_a_picture_stays_a_block() {
    let alone = format!("<w:r>{}</w:r>", drawing("Alone"));
    for text in plain_text_routes(&alone) {
        assert_eq!(text, "[image: Alone]\n");
    }
    let blank = format!("<w:r>{}</w:r>{}", drawing("Alone"), spaced_run("  "));
    for text in plain_text_routes(&blank) {
        assert_eq!(text, "[image: Alone]\n\n  \n");
    }
    let padded = format!("{}<w:r>{}</w:r>", spaced_run("  "), drawing("Alone"));
    for text in plain_text_routes(&padded) {
        assert_eq!(text, "  \n\n[image: Alone]\n");
    }
    let same_run = format!(
        r#"<w:r><w:t xml:space="preserve">  </w:t>{}</w:r>"#,
        drawing("Alone")
    );
    for text in plain_text_routes(&same_run) {
        assert_eq!(text, "  \n\n[image: Alone]\n");
    }
}

#[test]
fn a_picture_next_to_a_page_break_stays_a_block() {
    let page_break = r#"<w:r><w:br w:type="page"/></w:r>"#;
    let after = format!(
        "<w:r>{}</w:r>{page_break}{}",
        drawing("Lead"),
        text_run("After")
    );
    for text in plain_text_routes(&after) {
        assert_eq!(text, "[image: Lead]\n\nAfter\n");
    }
    let before = format!(
        "{}{page_break}<w:r>{}</w:r>",
        text_run("Before"),
        drawing("Trail")
    );
    for text in plain_text_routes(&before) {
        assert_eq!(text, "Before\n\n[image: Trail]\n");
    }
}

#[test]
fn an_anchored_picture_stays_a_block() {
    let anchored = anchored("Float");
    let paragraph = format!(
        "{}<w:r>{anchored}</w:r>{}",
        text_run("Before"),
        text_run("After")
    );
    for text in plain_text_routes(&paragraph) {
        assert_eq!(text, "Before\n\n[image: Float]\n\nAfter\n");
    }
}

fn anchored(caption: &str) -> String {
    drawing(caption).replace("wp:inline", "wp:anchor")
}

#[test]
fn an_inline_picture_next_to_an_anchored_picture_without_text_stays_a_block() {
    let before = format!(
        "<w:r>{}</w:r><w:r>{}</w:r>{}",
        drawing("A"),
        anchored("B"),
        text_run("text")
    );
    for text in plain_text_routes(&before) {
        assert_eq!(text, "[image: A]\n\n[image: B]\n\ntext\n");
    }
    let after = format!(
        "{}<w:r>{}</w:r><w:r>{}</w:r>",
        text_run("text"),
        anchored("B"),
        drawing("A")
    );
    for text in plain_text_routes(&after) {
        assert_eq!(text, "text\n\n[image: B]\n\n[image: A]\n");
    }
    let mixed = format!(
        "<w:r>{}</w:r><w:r>{}</w:r><w:r>{}</w:r><w:r><w:rPr><w:b/></w:rPr><w:t>here tap</w:t></w:r><w:r>{}</w:r>",
        drawing("A"),
        drawing(""),
        anchored("B"),
        drawing("two&#10;lines")
    );
    for text in plain_text_routes(&mixed) {
        assert_eq!(
            text,
            "[image: A]\n\n[image]\n\n[image: B]\n\nhere tap[image: two\nlines]\n"
        );
    }
}

#[test]
fn a_picture_in_the_same_run_at_the_end_of_a_sentence_stays_inline() {
    let paragraph = format!(
        r#"<w:r><w:t xml:space="preserve">sentence ends with </w:t>{}</w:r>"#,
        drawing("x")
    );
    for text in plain_text_routes(&paragraph) {
        assert_eq!(text, "sentence ends with [image: x]\n");
    }
}

#[test]
fn an_inline_picture_labels_itself_with_its_alt_text_before_its_title() {
    let sentence = |picture: String| {
        format!(
            "{}<w:r>{picture}</w:r>{}",
            text_run("Before "),
            text_run(" after")
        )
    };
    for (attributes, label) in [
        (r#"name="P" descr="Alt" title="Title""#, "[image: Alt]"),
        (r#"name="P" title="Title""#, "[image: Title]"),
        (r#"name="P" descr="  " title="Title""#, "[image: Title]"),
        (r#"name="P" descr="Alt""#, "[image: Alt]"),
        (r#"name="Only name""#, "[image]"),
    ] {
        let picture = drawing("x").replace(r#"name="Picture" descr="x""#, attributes);
        for text in plain_text_routes(&sentence(picture)) {
            assert_eq!(text, format!("Before {label} after\n"), "{attributes}");
        }
    }
}
