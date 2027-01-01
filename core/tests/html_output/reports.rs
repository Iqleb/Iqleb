use std::collections::BTreeSet;

use super::support::*;
use crate::common::reason_locales::assert_reasons;
use iqleb_core::rich_content::{
    diagnostic_reason_ids, write_html, CanvasSize, Document, DocumentBlock, DocumentPage,
    DocumentPageContent, HeaderFooter, HeaderFooterId, InlineImage, Link, ListItem, Paragraph,
    RgbColor, Run, TextStyle,
};

fn everything_omitted() -> Document {
    let (mut document, media) = with_media(Default::default(), "m", "image/svg+xml", b"x".to_vec());
    let run = |text: &str, link: Option<&str>, style: TextStyle| Run {
        text: text.to_owned(),
        style,
        link: link.map(|target| Link {
            target: target.to_owned(),
            title: None,
        }),
        image: None,
    };
    let styled = TextStyle {
        font_family: Some("Arial".to_owned()),
        font_size_half_points: Some(24),
        color: Some(RgbColor {
            red: 1,
            green: 2,
            blue: 3,
        }),
        ..TextStyle::default()
    };
    document.sections.push(Default::default());
    document.sections[0].blocks = vec![
        image_block(&media, Some("x")),
        DocumentBlock::Paragraph(Paragraph {
            runs: vec![
                run("styled\u{1}", Some("javascript:x"), styled),
                Run {
                    image: Some(InlineImage {
                        alt_text: None,
                        description: None,
                    }),
                    ..Run::default()
                },
            ],
            ..Paragraph::default()
        }),
    ];
    document.metadata.subject = Some("subject".to_owned());
    document
        .header_footers
        .insert(HeaderFooterId("h".to_owned()), HeaderFooter::default());
    document.pages.push(DocumentPage {
        number: 1,
        canvas: CanvasSize {
            width_emu: 100,
            height_emu: 100,
        },
        rotation_degrees: 0,
        content: DocumentPageContent::Semantic(Vec::new()),
    });
    document
}

#[test]
fn every_omitted_construct_class_is_counted() {
    let report = write_html(&everything_omitted(), "f").unwrap();
    let constructs: BTreeSet<_> = report
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.construct.as_str())
        .collect();
    assert_eq!(
        constructs,
        BTreeSet::from([
            "control characters",
            "fixed pages",
            "headers and footers",
            "hyperlink target",
            "image",
            "inline image",
            "metadata",
            "text style",
        ])
    );
    for construct in [
        "control characters",
        "hyperlink target",
        "image",
        "inline image",
        "text style",
    ] {
        assert_eq!(count_of(&report.diagnostics, construct), 1, "{construct}");
    }
}

#[test]
fn every_html_reason_id_is_produced_and_translated() {
    let mut document = everything_omitted();
    let (document_with_transform, media) = with_media(document, "t", "image/png", PNG.to_vec());
    let (document_with_empty, empty) =
        with_media(document_with_transform, "e", "image/png", Vec::new());
    let (document_with_damaged, damaged) =
        with_media(document_with_empty, "d", "image/png", JPEG.to_vec());
    document = document_with_damaged;
    let DocumentBlock::Image(mut image) = image_block(&media, None) else {
        unreachable!()
    };
    image.rotation_degrees = 180;
    document.sections[0].blocks.extend([
        DocumentBlock::Image(image),
        image_block(&empty, None),
        image_block(&damaged, None),
        DocumentBlock::Paragraph(Paragraph {
            list: Some(ListItem {
                level: 0,
                number: Some(1),
                marker: "2.1.".to_owned(),
            }),
            ..text_paragraph("item")
        }),
    ]);
    let report = write_html(&document, "f").unwrap();
    let mut seen = BTreeSet::new();
    assert_reasons(&report.diagnostics, &mut seen);
    let expected: BTreeSet<String> = diagnostic_reason_ids()
        .into_iter()
        .filter(|id| id.starts_with("html-write-"))
        .map(str::to_owned)
        .collect();
    assert_eq!(seen, expected);
}

#[test]
fn a_clean_document_reports_nothing() {
    let report = write_html(
        &document_of(vec![DocumentBlock::Paragraph(text_paragraph("plain"))]),
        "f",
    )
    .unwrap();
    assert!(report.diagnostics.is_empty());
}

#[test]
fn markdown_input_diagnostics_travel_with_the_output() {
    let (_, diagnostics) = convert_to_html("doc.md", b"> quoted\n\ntext\n");
    assert!(
        diagnostics.iter().any(|d| d.construct == "block quote"),
        "{diagnostics:?}"
    );
}
