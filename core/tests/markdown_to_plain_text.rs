use crate::common;
use crate::common::options::options_for;
use crate::common::to_plain_text;

use std::fs;

use common::markdown_lists::{LIST_ITEM_BLOCK_CASES, NESTED_LIST_CASES};
use common::write_file;
use iqleb_core::rich_content::{Diagnostic, DiagnosticAction, DiagnosticCode};
use iqleb_core::{convert, DocumentConversionFidelity, InputFormat, IqlebError, OutputFormat};

const UNICODE_RTL_TABLE_AND_CODE: &str = "# عنوان التقرير\r\n\r\nParagraph with  two spaces, `رمز`, and שלום.\r\n\r\n| Key | Value |\r\n| --- | --- |\r\n| one | ١ |\r\n\r\n```rust\r\nlet قيمة = ١;\r\nlet نتيجة = قيمة;\r\n```\r\n";

const EXPECTED: &str = "عنوان التقرير\n\nParagraph with  two spaces, رمز, and שלום.\n\nKey | Value\none | ١\n\nlet قيمة = ١;\nlet نتيجة = قيمة;\n";

const CRLF_CHARACTER_REFERENCE_CASES: &[(&str, &str, &str)] = &[
    (
        "paragraph crlf",
        "first&#13;&#10;second\n",
        "first\nsecond\n",
    ),
    ("paragraph lone cr", "first&#13;second\n", "first\nsecond\n"),
    ("paragraph lone lf", "first&#10;second\n", "first\nsecond\n"),
    (
        "table cell crlf",
        "| text |\n| --- |\n| first&#13;&#10;second |\n",
        "text\nfirst second\n",
    ),
];

#[test]
fn crlf_character_references_normalize_to_a_single_separator() {
    let directory = tempfile::tempdir().expect("tempdir");
    for (index, (name, markdown, expected)) in CRLF_CHARACTER_REFERENCE_CASES.iter().enumerate() {
        let source = write_file(directory.path(), &format!("crlf-{index}.md"), markdown);
        let output = directory.path().join(format!("crlf-{index}.txt"));
        to_plain_text(&source, &output).expect("Markdown plain-text conversion");
        assert_eq!(
            fs::read_to_string(&output).expect("plain-text output"),
            *expected,
            "{name}"
        );
    }
}

fn assert_no_list_diagnostic(diagnostics: &[Diagnostic]) {
    assert!(diagnostics
        .iter()
        .all(|diagnostic| diagnostic.construct != "list"));
}

const NESTED_LIST_TEXT: [&str; 6] = [
    "• parent\n\n  o child\n\n• next\n",
    "• parent\n\n  o child\n\n• next\n",
    "1. parent\n\n  1. child\n\n2. next\n",
    "1. parent\n\n  1. child\n\n2. next\n",
    "• parent\n\n  1. child\n\n    • grandchild\n\n• next\n",
    "• parent\n\n  o child\n\ncontinuation\n\n• next\n",
];

const LIST_ITEM_BLOCK_TEXT: [&str; 5] = [
    "1. Install the package:\n\nnpm install foo\n\n2. Run it.\n",
    "• Note first\n\nquoted remark\n\n• Second item\n",
    "• Heading item\n\nSub heading\n\n• Second item\n",
    "• Prices below\n\na | b\n1 | 2\n\n• Second item\n",
    "• Heading\n\n• code\n\na | b\n1 | 2\n\n• text\n",
];

#[test]
fn nested_list_paragraphs_render_in_source_order() {
    let directory = tempfile::tempdir().expect("tempdir");
    for (index, (name, markdown, _)) in NESTED_LIST_CASES.iter().enumerate() {
        let source = write_file(
            directory.path(),
            &format!("nested-list-{index}.md"),
            markdown,
        );
        let output = directory.path().join(format!("nested-list-{index}.txt"));

        let report = to_plain_text(&source, &output).expect("Markdown plain-text conversion");
        let expected = NESTED_LIST_TEXT[index];
        assert_eq!(
            fs::read_to_string(&output).expect("plain-text output"),
            expected,
            "{name}"
        );
        assert_no_list_diagnostic(&report.document.expect("document report").diagnostics);
    }
}

#[test]
fn list_item_text_renders_before_nested_blocks() {
    let directory = tempfile::tempdir().expect("tempdir");
    for (index, (name, markdown, _)) in LIST_ITEM_BLOCK_CASES.iter().enumerate() {
        let source = write_file(
            directory.path(),
            &format!("list-item-blocks-{index}.md"),
            markdown,
        );
        let output = directory
            .path()
            .join(format!("list-item-blocks-{index}.txt"));

        to_plain_text(&source, &output).expect("Markdown plain-text conversion");
        assert_eq!(
            fs::read_to_string(&output).expect("plain-text output"),
            LIST_ITEM_BLOCK_TEXT[index],
            "{name}"
        );
    }
}

#[test]
fn api_flattens_unicode_rtl_tables_and_code_deterministically() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(
        directory.path(),
        "notes.markdown",
        UNICODE_RTL_TABLE_AND_CODE,
    );
    let first = directory.path().join("first.txt");
    let second = directory.path().join("second.txt");

    let first_report =
        to_plain_text(&source, &first).expect("first explicit plain-text conversion");
    let second_report =
        to_plain_text(&source, &second).expect("second explicit plain-text conversion");

    assert_eq!(fs::read_to_string(&first).unwrap(), EXPECTED);
    assert_eq!(fs::read(&first).unwrap(), fs::read(&second).unwrap());
    assert_eq!(first_report.rows, 0);
    assert_eq!(first_report.output_bytes, EXPECTED.len() as u64);
    assert_eq!(second_report.output_bytes, EXPECTED.len() as u64);
    let document = first_report.document.expect("document report");
    assert_eq!(document.pages, None);
    assert_eq!(document.fallback_pages, 0);
    assert_eq!(
        document.fidelity,
        DocumentConversionFidelity::PlainTextFlattened
    );
    assert!(document.diagnostics.iter().any(|diagnostic| {
        diagnostic.code == DiagnosticCode::FidelityLoss
            && diagnostic.action == DiagnosticAction::Flattened
            && diagnostic.construct == "document formatting"
    }));
}

#[test]
fn generic_api_uses_plain_text_only_for_markdown_and_keeps_empty_documents_empty() {
    let directory = tempfile::tempdir().expect("tempdir");
    let source = write_file(directory.path(), "empty.md", "");
    let output = write_file(directory.path(), "empty.txt", "old output");
    let report = convert(
        &source,
        &output,
        &options_for(OutputFormat::PlainText),
        |_| {},
    )
    .expect("Markdown plain-text route");
    assert_eq!(fs::read_to_string(&output).unwrap(), "");
    assert_eq!(
        report.document.expect("document report").fidelity,
        DocumentConversionFidelity::PlainTextFlattened
    );

    let tabular = write_file(directory.path(), "table.txt", "name\tvalue\nAda\t1\n");
    let rejected = convert(
        &tabular,
        &directory.path().join("not-a-document.txt"),
        &options_for(OutputFormat::PlainText),
        |_| {},
    )
    .expect_err("tabular TXT must not gain document plain-text output");
    assert!(matches!(rejected, IqlebError::UnsupportedConversion { .. }));
    assert_eq!(InputFormat::from_extension("txt"), Some(InputFormat::Txt));
    assert_eq!(
        OutputFormat::from_token("plain-text"),
        Some(OutputFormat::PlainText)
    );
    assert!(OutputFormat::from_token("txt").is_none());
}

#[test]
fn tight_list_item_rule_and_html_block_keep_text_separate() {
    let directory = tempfile::tempdir().expect("tempdir");
    for (name, markdown) in [
        ("rule_glue", "- Step one\n  ***\n  Step two\n- Next\n"),
        (
            "html_glue",
            "- Step one\n  <!-- note -->\n  Step two\n- Next\n",
        ),
    ] {
        let source = write_file(directory.path(), &format!("{name}.md"), markdown);
        let output = directory.path().join(format!("{name}.txt"));
        to_plain_text(&source, &output).expect("Markdown plain-text conversion");
        let text = fs::read_to_string(&output).expect("plain-text output");
        assert!(!text.contains("Step oneStep two"), "{name}: {text:?}");
        let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
        assert_eq!(lines, ["• Step one", "Step two", "• Next"], "{name}");
    }
}
