use std::collections::BTreeMap;

use iqleb_core::rich_content::{
    CanvasRect, CanvasSize, Diagnostic, DiagnosticAction, DiagnosticLocation, DocumentPage,
    DocumentPageContent, FidelityImpact, Image, MediaId, ModelValidationError, PageElement,
    PageElementContent, Paragraph, ParagraphStyle, Presentation, Run, SimpleTable, TableCell,
    TableRow,
};

fn paragraph(text: &str) -> Paragraph {
    Paragraph {
        style: ParagraphStyle::default(),
        runs: vec![Run {
            text: text.into(),
            ..Run::default()
        }],
        list: None,
        continues_item: None,
    }
}

fn image(id: &str) -> Image {
    Image {
        media: MediaId(id.into()),
        alt_text: Some("A local diagram".into()),
        description: None,
        size: None,
        flip_horizontal: false,
        flip_vertical: false,
        rotation_degrees: 0,
    }
}

#[test]
fn document_model_keeps_supported_semantics_and_structured_diagnostics() {
    let media_id = MediaId("image-1".into());
    let document = iqleb_core::rich_content::Document {
        media: BTreeMap::from([(
            media_id.clone(),
            iqleb_core::rich_content::EmbeddedMedia {
                media_type: "image/png".into(),
                bytes: vec![0x89, b'P', b'N', b'G'],
            },
        )]),
        sections: vec![iqleb_core::rich_content::DocumentSection {
            blocks: vec![
                iqleb_core::rich_content::DocumentBlock::Paragraph(Paragraph {
                    style: ParagraphStyle {
                        heading: Some(iqleb_core::rich_content::HeadingLevel::Level1),
                        ..ParagraphStyle::default()
                    },
                    runs: vec![Run {
                        text: "Offline report".into(),
                        ..Run::default()
                    }],
                    list: None,
                    continues_item: None,
                }),
                iqleb_core::rich_content::DocumentBlock::Table(SimpleTable {
                    rows: vec![TableRow {
                        cells: vec![TableCell {
                            paragraphs: vec![paragraph("value")],
                        }],
                    }],
                    ..SimpleTable::default()
                }),
                iqleb_core::rich_content::DocumentBlock::Image(image("image-1")),
                iqleb_core::rich_content::DocumentBlock::PageBreak,
            ],
            ..Default::default()
        }],
        diagnostics: vec![Diagnostic::unsupported(
            DiagnosticLocation {
                package_part: Some("word/document.xml".into()),
                ..DiagnosticLocation::default()
            },
            "tracked change",
            DiagnosticAction::Omitted,
            FidelityImpact::PartialContent,
            "Tracked changes are not part of the declared semantic subset.",
        )
        .expect("omission is a safe warning")],
        ..Default::default()
    };

    document.validate().expect("a complete local media catalog");
    let diagnostic = &document.diagnostics[0];
    assert_eq!(diagnostic.code.as_str(), "unsupported-content");
    assert_eq!(diagnostic.action, DiagnosticAction::Omitted);
    assert_eq!(
        diagnostic.location.package_part.as_deref(),
        Some("word/document.xml")
    );
    assert_eq!(
        document.media.get(&media_id).unwrap().bytes,
        [0x89, b'P', b'N', b'G']
    );
}

#[test]
fn document_validation_refuses_dangling_media_and_ragged_tables() {
    let dangling = iqleb_core::rich_content::Document {
        sections: vec![iqleb_core::rich_content::DocumentSection {
            blocks: vec![iqleb_core::rich_content::DocumentBlock::Image(image(
                "missing",
            ))],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        dangling.validate(),
        Err(ModelValidationError::DanglingMedia {
            id: MediaId("missing".into()),
        })
    );

    let ragged = iqleb_core::rich_content::Document {
        sections: vec![iqleb_core::rich_content::DocumentSection {
            blocks: vec![iqleb_core::rich_content::DocumentBlock::Table(
                SimpleTable {
                    rows: vec![
                        TableRow {
                            cells: vec![TableCell::default()],
                        },
                        TableRow { cells: vec![] },
                    ],
                    ..SimpleTable::default()
                },
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        ragged.validate(),
        Err(ModelValidationError::RaggedTable {
            row: 1,
            expected_cells: 1,
            actual_cells: 0,
        })
    );
}

#[test]
fn fixed_pages_hold_positioned_content_and_require_a_visible_fallback_warning() {
    let image_id = MediaId("page-image".into());
    let positioned = iqleb_core::rich_content::Document {
        media: BTreeMap::from([(
            image_id.clone(),
            iqleb_core::rich_content::EmbeddedMedia {
                media_type: "image/jpeg".into(),
                bytes: vec![0xff, 0xd8, 0xff, 0xd9],
            },
        )]),
        pages: vec![DocumentPage {
            number: 1,
            canvas: CanvasSize {
                width_emu: 100,
                height_emu: 200,
            },
            rotation_degrees: 0,
            content: DocumentPageContent::Semantic(vec![PageElement {
                reading_order: 0,
                bounds: CanvasRect {
                    x_emu: 1,
                    y_emu: 2,
                    width_emu: 3,
                    height_emu: 4,
                },
                content: PageElementContent::Paragraph(paragraph("positioned text")),
            }]),
        }],
        ..Default::default()
    };
    positioned
        .validate()
        .expect("positioned fixed-page content is valid");

    let missing_fallback_warning = iqleb_core::rich_content::Document {
        media: positioned.media.clone(),
        pages: vec![DocumentPage {
            number: 1,
            canvas: CanvasSize {
                width_emu: 100,
                height_emu: 200,
            },
            rotation_degrees: 0,
            content: DocumentPageContent::ImageFallback(image_id_to_image(&image_id)),
        }],
        ..Default::default()
    };
    assert_eq!(
        missing_fallback_warning.validate(),
        Err(ModelValidationError::MissingPageFallbackDiagnostic { page: 1 })
    );
}

fn image_id_to_image(id: &MediaId) -> Image {
    Image {
        media: id.clone(),
        alt_text: None,
        description: None,
        size: Some(CanvasSize {
            width_emu: 100,
            height_emu: 200,
        }),
        flip_horizontal: false,
        flip_vertical: false,
        rotation_degrees: 0,
    }
}

#[test]
fn diagnostics_distinguish_safe_warnings_from_refusals() {
    let location = DiagnosticLocation::default();
    assert_eq!(
        Diagnostic::unsupported(
            location.clone(),
            "macro",
            DiagnosticAction::Refused,
            FidelityImpact::Refused,
            "Active content must not run.",
        ),
        Err(iqleb_core::rich_content::DiagnosticValidationError::WarningCannotRefuse)
    );

    let refusal = Diagnostic::refusal(
        iqleb_core::rich_content::DiagnosticCode::UnsafeContent,
        location,
        "macro",
        "Active content must not run.",
    );
    assert!(refusal.validate().is_ok());

    let refused_document = iqleb_core::rich_content::Document {
        diagnostics: vec![refusal.clone()],
        ..Default::default()
    };
    assert_eq!(
        refused_document.validate(),
        Err(ModelValidationError::RefusedDiagnostic {
            construct: "macro".into(),
        })
    );

    let refused_presentation = Presentation {
        diagnostics: vec![refusal],
        ..Default::default()
    };
    assert_eq!(
        refused_presentation.validate(),
        Err(ModelValidationError::RefusedDiagnostic {
            construct: "macro".into(),
        })
    );

    let invalid = iqleb_core::rich_content::Document {
        diagnostics: vec![Diagnostic {
            code: iqleb_core::rich_content::DiagnosticCode::UnsupportedContent,
            severity: iqleb_core::rich_content::DiagnosticSeverity::Warning,
            location: DiagnosticLocation::default(),
            construct: "embedded package".into(),
            action: DiagnosticAction::Refused,
            fidelity_impact: FidelityImpact::Refused,
            message: "The model must not carry a refusal as a warning.".into(),
            reason: None,
        }],
        ..Default::default()
    };
    assert_eq!(
        invalid.validate(),
        Err(ModelValidationError::InvalidDiagnostic(
            iqleb_core::rich_content::DiagnosticValidationError::WarningCannotRefuse
        ))
    );
}

fn linked_run(text: &str, target: &str) -> Run {
    Run {
        text: text.into(),
        link: Some(iqleb_core::rich_content::Link {
            target: target.into(),
            title: None,
        }),
        ..Run::default()
    }
}

#[test]

fn inspection_counts_a_link_split_over_runs_once_and_an_inherited_header_once() {
    use iqleb_core::rich_content::{
        summarize_document, Document, DocumentBlock, DocumentSection, HeaderFooter, HeaderFooterId,
        HeaderFooterSet,
    };
    let header = HeaderFooterId("header1".into());
    let section = |text: &str| DocumentSection {
        blocks: vec![DocumentBlock::Paragraph(paragraph(text))],
        headers: HeaderFooterSet {
            default: Some(header.clone()),
            ..HeaderFooterSet::default()
        },
        footers: HeaderFooterSet::default(),
    };
    let mut linked = paragraph("See ");
    linked.runs.extend([
        linked_run("the ", "https://example.com/docs"),
        linked_run("online ", "https://example.com/docs"),
        linked_run("docs", "https://example.com/docs"),
        Run {
            text: " and ".into(),
            ..Run::default()
        },
        linked_run("other", "https://example.com/other"),
    ]);
    let document = Document {
        header_footers: BTreeMap::from([(
            header.clone(),
            HeaderFooter {
                paragraphs: vec![paragraph("ACME Confidential")],
            },
        )]),
        sections: vec![
            DocumentSection {
                blocks: vec![DocumentBlock::Paragraph(linked)],
                ..section("")
            },
            section("Second"),
            section("Third"),
        ],
        ..Document::default()
    };
    let inspection = summarize_document(&document);
    assert_eq!(inspection.hyperlinks, 2);
    assert_eq!(inspection.header_paragraphs, 1);
    assert_eq!(
        inspection.text_preview.matches("ACME Confidential").count(),
        1
    );
}

#[test]

fn plain_text_writes_a_bare_image_label_for_blank_alt_text() {
    use iqleb_core::rich_content::{
        write_plain_text, Document, DocumentBlock, DocumentSection, EmbeddedMedia,
    };
    let mut blank = image("m1");
    blank.alt_text = Some(String::new());
    let mut spaced = image("m1");
    spaced.alt_text = Some("  ".into());
    spaced.description = Some("Fallback".into());
    let document = Document {
        media: BTreeMap::from([(
            MediaId("m1".into()),
            EmbeddedMedia {
                media_type: "image/png".into(),
                bytes: vec![1],
            },
        )]),
        sections: vec![DocumentSection {
            blocks: vec![DocumentBlock::Image(blank), DocumentBlock::Image(spaced)],
            ..DocumentSection::default()
        }],
        ..Document::default()
    };
    let text = write_plain_text(&document).expect("plain text").text;
    assert_eq!(text, "[image]\n\n[image: Fallback]\n");
}
