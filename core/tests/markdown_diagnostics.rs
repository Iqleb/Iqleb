use std::collections::BTreeMap;

use iqleb_core::rich_content::{
    read_markdown, read_markdown_file, write_markdown, Diagnostic, DiagnosticAction,
    DiagnosticCode, DiagnosticLocation, Document, DocumentBlock, DocumentSection, EmbeddedMedia,
    FidelityImpact, Image, MarkdownWriteError, MediaId, Metadata, Paragraph, ParagraphStyle,
};
use iqleb_formats::{InputFormat, OutputFormat};

use super::markdown_support::{
    all_paragraph_texts, assert_one_diagnostic_for, blocks, formatted_run, paragraph,
    paragraph_document, paragraph_text, plain_paragraph_texts,
};

#[test]
fn unsupported_constructs_are_visible_and_safe_text_is_retained() {
    let source = r#"> quoted

- item
- [x] done

```rust
let value = 1;
```

![local alt](https://example.com/image.png)

<div>raw</div>

---

~~struck~~ and note[^1]

[^1]: footnote body
"#;
    let report = read_markdown(source).expect("unsupported input is diagnosed");
    let constructs: Vec<&str> = report
        .document
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.construct.as_str())
        .collect();
    for construct in [
        "block quote",
        "task-list marker",
        "code block",
        "image",
        "raw HTML",
        "thematic break",
        "footnote reference",
        "footnote definition",
    ] {
        assert!(constructs.contains(&construct), "missing {construct:?}");
    }

    let retained: String = blocks(&report.document)
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some(paragraph_text(paragraph)),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    for text in [
        "quoted",
        "item",
        "done",
        "let value = 1;",
        "local alt",
        "struck",
        "note",
        "footnote body",
    ] {
        assert!(
            retained.contains(text),
            "missing retained text {text:?} in {retained:?}; report={report:#?}"
        );
    }
}

#[test]
fn serializer_diagnoses_unsupported_model_content_and_refuses_invalid_models() {
    let image_id = MediaId("image-1".into());
    let document = Document {
        metadata: Metadata {
            title: Some("Not serialized".into()),
            ..Metadata::default()
        },
        media: BTreeMap::from([(
            image_id.clone(),
            EmbeddedMedia {
                media_type: "image/png".into(),
                bytes: vec![1, 2, 3],
            },
        )]),
        sections: vec![DocumentSection {
            blocks: vec![DocumentBlock::Image(Image {
                media: image_id,
                alt_text: Some("alt".into()),
                description: None,
                size: None,
                flip_horizontal: false,
                flip_vertical: false,
                rotation_degrees: 0,
            })],
            ..DocumentSection::default()
        }],
        ..Document::default()
    };
    let report = write_markdown(&document).expect("safe diagnostic result");
    assert!(report.markdown.is_empty());
    for construct in ["metadata", "local media catalog", "image block"] {
        assert!(report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.construct == construct));
    }

    let invalid = Document {
        diagnostics: vec![Diagnostic::refusal(
            DiagnosticCode::UnsafeContent,
            DiagnosticLocation::default(),
            "active content",
            "Active content cannot reach a writer.",
        )],
        ..Document::default()
    };
    let error = write_markdown(&invalid).expect_err("refusal-bearing model");
    assert!(matches!(error, MarkdownWriteError::InvalidDocument(_)));
    assert_eq!(error.kind(), "invalid-document");
}

#[test]
fn markdown_writer_is_exposed_for_markdown_extensions() {
    for extension in ["md", "markdown"] {
        assert_eq!(
            InputFormat::from_extension(extension),
            Some(InputFormat::Markdown)
        );
        assert_eq!(
            OutputFormat::from_extension(extension),
            Some(OutputFormat::Markdown)
        );
    }
}

#[test]
fn existing_warning_diagnostics_are_returned_by_the_serializer() {
    let diagnostic = Diagnostic::unsupported(
        DiagnosticLocation::default(),
        "prior normalization",
        DiagnosticAction::Normalized,
        FidelityImpact::Minor,
        "The source adapter normalized a construct.",
    )
    .expect("valid warning");
    let document = Document {
        sections: vec![DocumentSection {
            blocks: vec![DocumentBlock::Paragraph(paragraph("content"))],
            ..DocumentSection::default()
        }],
        diagnostics: vec![diagnostic.clone()],
        ..Document::default()
    };
    assert_eq!(
        write_markdown(&document)
            .expect("serialize warning-bearing document")
            .diagnostics[0],
        diagnostic
    );
}

#[test]
fn merged_runs_with_unwritten_formatting_still_report_it_once() {
    let document = paragraph_document(vec![
        formatted_run("Hel", true, false, |style| style.underline = true),
        formatted_run("lo", true, false, |_| {}),
    ]);
    let written = write_markdown(&document).expect("write merged runs");
    assert_one_diagnostic_for(&written.diagnostics, "unsupported run formatting");
}

#[test]
fn repeated_unsafe_links_report_one_diagnostic() {
    let source: String = (0..1_025)
        .map(|index| format!("- [Section {index}](<file:///section-{index}>)\n"))
        .collect();
    let report = read_markdown(&source).expect("many in-page links read");
    assert_one_diagnostic_for(&report.document.diagnostics, "unsafe hyperlink target");
}

#[test]
fn repeated_hard_breaks_report_one_diagnostic() {
    let mut source = String::from("# Poems\n\n");
    for index in 0..1_030 {
        source.push_str(&format!("line {index}\\\n"));
    }
    source.push_str("end\n");
    let report = read_markdown(&source).expect("many hard breaks read");
    assert_one_diagnostic_for(&report.document.diagnostics, "hard line break");
}

#[test]
fn long_html_block_reports_one_diagnostic() {
    let mut source = String::from("<table>\n");
    for index in 0..1_084 {
        source.push_str(&format!("<tr><td>{index}</td></tr>\n"));
    }
    source.push_str("</table>\n");
    let report = read_markdown(&source).expect("long html block read");
    assert_eq!(report.document.diagnostics.len(), 1);
}

#[test]
fn many_named_style_paragraphs_write_one_diagnostic() {
    let styled = |index: usize| {
        DocumentBlock::Paragraph(Paragraph {
            style: ParagraphStyle {
                name: Some("Body Text".into()),
                ..ParagraphStyle::default()
            },
            ..paragraph(&format!("Paragraph {index}"))
        })
    };
    let document = Document {
        sections: vec![DocumentSection {
            blocks: (0..1_030).map(styled).collect(),
            ..DocumentSection::default()
        }],
        ..Document::default()
    };
    let report = write_markdown(&document).expect("many styled paragraphs write");
    assert_one_diagnostic_for(&report.diagnostics, "paragraph named style");
    assert_eq!(
        report
            .markdown
            .lines()
            .filter(|line| !line.is_empty())
            .count(),
        1_030
    );
}

#[test]
fn more_than_1024_distinct_diagnostics_still_refuse_writing() {
    let diagnostic = |index: usize| Diagnostic {
        code: DiagnosticCode::UnsupportedContent,
        severity: iqleb_core::rich_content::DiagnosticSeverity::Warning,
        location: DiagnosticLocation::default(),
        construct: format!("construct {index}"),
        action: DiagnosticAction::Omitted,
        fidelity_impact: FidelityImpact::Minor,
        message: "distinct".into(),
        reason: None,
    };
    let document = Document {
        diagnostics: (0..1_025).map(diagnostic).collect(),
        sections: vec![DocumentSection::default()],
        ..Document::default()
    };
    assert!(matches!(
        write_markdown(&document),
        Err(MarkdownWriteError::LimitExceeded {
            resource: "diagnostic count",
            ..
        })
    ));
}

#[test]
fn oversized_markdown_file_reports_its_real_size() {
    let actual: u64 = 64 * 1024 * 1024 + 7_000_000;
    let directory = tempfile::tempdir().expect("temp dir");
    let path = directory.path().join("big.md");
    std::fs::File::create(&path)
        .and_then(|file| file.set_len(actual))
        .expect("sparse file");
    let error = read_markdown_file(&path).expect_err("oversized file must refuse");
    let message = error.to_string();
    assert!(
        message.contains(&format!("{actual} bytes")),
        "message was {message}"
    );
}

#[test]
fn footnote_diagnostics_describe_retained_text() {
    let report = read_markdown("Text with a note.[^1]\n\n[^1]: The note body.\n")
        .expect("footnotes are diagnosed");
    let diagnostic = |construct: &str| {
        report
            .document
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.construct == construct)
            .unwrap_or_else(|| panic!("missing {construct:?}"))
    };

    let reference = diagnostic("footnote reference");
    assert_eq!(reference.action, DiagnosticAction::Normalized);
    assert_eq!(reference.fidelity_impact, FidelityImpact::Minor);
    assert!(reference.message.contains("retained"), "{reference:?}");

    let definition = diagnostic("footnote definition");
    assert_eq!(definition.action, DiagnosticAction::Flattened);
    assert_eq!(definition.fidelity_impact, FidelityImpact::PartialContent);
    assert!(definition.message.contains("retained"), "{definition:?}");

    let texts = plain_paragraph_texts(&report.document);
    assert_eq!(texts, ["Text with a note.[^1]", "The note body."]);
}

#[test]
fn page_break_marker_still_becomes_a_page_break() {
    let report =
        read_markdown("Before\n\n<!-- iqleb:page-break -->\n\nAfter\n").expect("markdown reads");
    assert!(matches!(
        blocks(&report.document)[1],
        DocumentBlock::PageBreak
    ));
    assert_eq!(blocks(&report.document).len(), 3);
}

#[test]
fn xml_invalid_characters_are_dropped_with_a_warning_naming_code_point_count_and_position() {
    let report =
        read_markdown("First\n\n\u{c}Second \u{1b}and\u{c} more\u{fffe}\n").expect("reads");
    assert_eq!(
        plain_paragraph_texts(&report.document),
        ["First", "Second and more"]
    );
    let warning = |construct: &str| {
        report
            .document
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.construct == construct)
            .unwrap_or_else(|| panic!("missing {construct}: {:?}", report.document.diagnostics))
    };
    let form_feed = warning("control character U+000C");
    assert_eq!(form_feed.code, DiagnosticCode::UnsupportedContent);
    assert_eq!(form_feed.action, DiagnosticAction::Omitted);
    assert!(form_feed.message.contains("2 occurrences"));
    assert!(form_feed.message.contains("line 3, column 1"));
    let escape = &warning("control character U+001B").message;
    assert!(escape.contains("1 occurrence of U+001B was removed"));
    assert!(escape.contains("line 3, column 9"));
    assert!(warning("control character U+FFFE")
        .message
        .contains("line 3, column 19"));
}

#[test]
fn control_character_references_are_dropped_with_a_located_warning() {
    for reference in ["&#1;", "&#x1F;", "&#xFFFE;", "&#xFFFF;"] {
        let report = read_markdown(&format!("a {reference} b\n")).expect("reads");
        assert_eq!(plain_paragraph_texts(&report.document), ["a  b"]);
        let warning = report
            .document
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.construct.starts_with("control character"))
            .unwrap_or_else(|| panic!("missing warning for {reference}"));
        assert_eq!(warning.code, DiagnosticCode::UnsupportedContent);
        assert_eq!(warning.action, DiagnosticAction::Omitted);
        assert!(warning.message.contains("line 1, column 3"), "{warning:?}");
    }
}

#[test]
fn control_character_references_merge_with_raw_characters_in_one_warning() {
    let report = read_markdown("x\n\n# h&#1;\n\n| t |\n|---|\n| \u{1}c&#1; |\n\n<p>&#1;</p>\n")
        .expect("reads");
    let warnings = report
        .document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "control character U+0001")
        .collect::<Vec<_>>();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].message.contains("4 occurrences"),
        "{warnings:?}"
    );
    assert!(
        warnings[0].message.contains("line 3, column 4"),
        "{warnings:?}"
    );
}

#[test]
fn control_character_references_in_link_titles_are_dropped() {
    let report = read_markdown("[x](https://example.com \"t&#1;t\")\n").expect("reads");
    assert!(!format!("{:?}", report.document.sections).contains("\\u{1}"));
}

#[test]
fn control_character_references_stay_literal_in_code() {
    assert_eq!(
        all_paragraph_texts("a `&#1;` b\n\n```\n&#x1F;\n```\n"),
        ["a &#1; b", "&#x1F;"]
    );
    let report = read_markdown("a `&#1;` b\n").expect("reads");
    assert!(report.document.diagnostics.is_empty());
}
