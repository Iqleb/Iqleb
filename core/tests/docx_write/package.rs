use super::support::*;
use crate::common;
use common::assert_picture_properties_match_drawings;
use iqleb_core::rich_content::{
    read_docx, write_docx, CanvasRect, CanvasSize, Document, DocumentBlock, DocumentPage,
    DocumentPageContent, DocumentSection, EmbeddedMedia, HeaderFooter, HeaderFooterId,
    HeaderFooterSet, HeadingLevel, Image, Link, MediaId, Metadata, PageElement, PageElementContent,
    Paragraph, ParagraphAlignment, ParagraphStyle, RgbColor, Run, SimpleTable, TableCell, TableRow,
    TextDirection, TextStyle,
};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use zip::ZipArchive;

fn sample_document() -> Document {
    let header = HeaderFooterId("header-source-id".into());
    let footer = HeaderFooterId("footer-source-id".into());
    let media = MediaId("untrusted-user-media-name".into());
    Document {
        metadata: Metadata {
            title: Some("DOC-4 semantic sample".into()),
            subject: Some("Interoperable deterministic output".into()),
            authors: vec!["Iqleb test".into()],
            keywords: vec!["docx".into(), "offline".into()],
            language: Some("en-GB".into()),
            description: Some("Canonical model writer regression".into()),
        },
        media: BTreeMap::from([(
            media.clone(),
            EmbeddedMedia {
                media_type: "image/png".into(),
                bytes: IMAGE_BYTES.to_vec(),
            },
        )]),
        header_footers: BTreeMap::from([
            (
                header.clone(),
                HeaderFooter {
                    paragraphs: vec![paragraph("Document header")],
                },
            ),
            (
                footer.clone(),
                HeaderFooter {
                    paragraphs: vec![paragraph("Document footer")],
                },
            ),
        ]),
        sections: vec![
            DocumentSection {
                blocks: vec![
                    DocumentBlock::Paragraph(Paragraph {
                        style: ParagraphStyle {
                            heading: Some(HeadingLevel::Level1),
                            alignment: ParagraphAlignment::Center,
                            ..ParagraphStyle::default()
                        },
                        runs: vec![Run {
                            text: "R&D 🚀 مرحبا".into(),
                            style: TextStyle {
                                bold: true,
                                italic: true,
                                underline: true,
                                font_family: Some("Noto Sans".into()),
                                font_size_half_points: Some(24),
                                color: Some(RgbColor {
                                    red: 0x11,
                                    green: 0x22,
                                    blue: 0x33,
                                }),
                                ..TextStyle::default()
                            },
                            link: None,
                            image: None,
                        }],
                        list: None,
                        continues_item: None,
                    }),
                    DocumentBlock::Paragraph(Paragraph {
                        style: ParagraphStyle {
                            name: Some("Body custom".into()),
                            direction: TextDirection::RightToLeft,
                            ..ParagraphStyle::default()
                        },
                        runs: vec![
                            Run {
                                text: "שלום\tline one\nline two".into(),
                                style: TextStyle {
                                    name: Some("Emphasis custom".into()),
                                    direction: Some(TextDirection::RightToLeft),
                                    ..TextStyle::default()
                                },
                                link: None,
                                image: None,
                            },
                            Run {
                                text: " HTTPS".into(),
                                style: TextStyle::default(),
                                link: Some(Link {
                                    target: "https://example.invalid/report?q=1#top".into(),
                                    title: Some("External example".into()),
                                }),
                                image: None,
                            },
                            Run {
                                text: " email".into(),
                                style: TextStyle::default(),
                                link: Some(Link {
                                    target: "mailto:reader@example.invalid".into(),
                                    title: None,
                                }),
                                image: None,
                            },
                        ],
                        list: None,
                        continues_item: None,
                    }),
                    DocumentBlock::Image(Image {
                        media: media.clone(),
                        alt_text: Some("Accessible chart".into()),
                        description: Some("Quarterly chart".into()),
                        size: Some(CanvasSize {
                            width_emu: 914_400,
                            height_emu: 457_200,
                        }),
                        flip_horizontal: false,
                        flip_vertical: false,
                        rotation_degrees: 0,
                    }),
                    DocumentBlock::Table(SimpleTable {
                        rows: vec![
                            TableRow {
                                cells: vec![
                                    TableCell {
                                        paragraphs: vec![paragraph("A1")],
                                    },
                                    TableCell {
                                        paragraphs: vec![paragraph("B1")],
                                    },
                                ],
                            },
                            TableRow {
                                cells: vec![
                                    TableCell {
                                        paragraphs: vec![paragraph("A2")],
                                    },
                                    TableCell {
                                        paragraphs: vec![paragraph("B2")],
                                    },
                                ],
                            },
                        ],
                        ..SimpleTable::default()
                    }),
                    DocumentBlock::PageBreak,
                    DocumentBlock::Paragraph(paragraph("End of section one")),
                ],
                headers: HeaderFooterSet {
                    default: Some(header.clone()),
                    ..HeaderFooterSet::default()
                },
                footers: HeaderFooterSet {
                    default: Some(footer.clone()),
                    ..HeaderFooterSet::default()
                },
            },
            DocumentSection {
                blocks: vec![DocumentBlock::Paragraph(paragraph("Section two"))],
                headers: HeaderFooterSet {
                    default: Some(header),
                    ..HeaderFooterSet::default()
                },
                footers: HeaderFooterSet {
                    default: Some(footer),
                    ..HeaderFooterSet::default()
                },
            },
        ],
        pages: Vec::new(),
        diagnostics: Vec::new(),
    }
}

#[test]
fn canonical_document_writes_deterministically_and_reopens_through_doc3() {
    let directory = tempfile::tempdir().expect("test output directory");
    let first = output_path(&directory, "first.docx");
    let second = output_path(&directory, "second.docx");
    let document = sample_document();

    let first_report = write_docx(&document, &first).expect("first DOCX write");
    let second_report = write_docx(&document, &second).expect("second DOCX write");
    let first_bytes = fs::read(&first).expect("first DOCX bytes");
    let second_bytes = fs::read(&second).expect("second DOCX bytes");

    assert_eq!(
        first_bytes, second_bytes,
        "the same model must be byte-stable"
    );
    assert_eq!(first_report.output_bytes as usize, first_bytes.len());
    assert!(first_report.diagnostics.is_empty());
    assert_eq!(second_report.output_bytes as usize, second_bytes.len());

    let mut archive = ZipArchive::new(fs::File::open(&first).expect("open package"))
        .expect("generated output is a ZIP");
    let entries = (0..archive.len())
        .map(|index| {
            archive
                .by_index(index)
                .expect("package entry")
                .name()
                .unwrap()
                .into_owned()
        })
        .collect::<Vec<_>>();
    assert_eq!(
        entries,
        [
            "[Content_Types].xml",
            "_rels/.rels",
            "docProps/core.xml",
            "docProps/app.xml",
            "word/document.xml",
            "word/_rels/document.xml.rels",
            "word/styles.xml",
            "word/footer1.xml",
            "word/header1.xml",
            "word/media/image1.png",
        ]
    );

    let reopened = read_docx(&first)
        .expect("DOC-3 reopens DOC-4 output")
        .document;
    assert_eq!(reopened.metadata, document.metadata);
    assert!(
        reopened.diagnostics.is_empty(),
        "owned package needs no loss warning"
    );
    assert_eq!(reopened.sections.len(), 2);
    assert_eq!(reopened.header_footers.len(), 2);
    assert_eq!(
        reopened.sections[0].headers.default, reopened.sections[1].headers.default,
        "each emitted section preserves its effective header"
    );
    assert_eq!(
        reopened.sections[0].footers.default, reopened.sections[1].footers.default,
        "each emitted section preserves its effective footer"
    );

    let heading = match &reopened.sections[0].blocks[0] {
        DocumentBlock::Paragraph(paragraph) => paragraph,
        other => panic!("expected heading paragraph, found {other:?}"),
    };
    assert_eq!(heading.style.name, None);
    assert_eq!(heading.style.heading, Some(HeadingLevel::Level1));
    assert_eq!(heading.style.alignment, ParagraphAlignment::Center);
    assert_eq!(heading.runs[0].text, "R&D 🚀 مرحبا");
    assert!(heading.runs[0].style.bold);
    assert!(heading.runs[0].style.italic);
    assert!(heading.runs[0].style.underline);
    assert_eq!(
        heading.runs[0].style.font_family.as_deref(),
        Some("Noto Sans")
    );

    let paragraph = match &reopened.sections[0].blocks[1] {
        DocumentBlock::Paragraph(paragraph) => paragraph,
        other => panic!("expected styled paragraph, found {other:?}"),
    };
    assert_eq!(paragraph.style.name.as_deref(), Some("Body custom"));
    assert_eq!(paragraph.style.direction, TextDirection::RightToLeft);
    assert_eq!(
        paragraph.runs[0].style.name.as_deref(),
        Some("Emphasis custom")
    );
    assert_eq!(paragraph.runs[0].text, "שלום\tline one\nline two");
    assert_eq!(
        paragraph.runs[1]
            .link
            .as_ref()
            .map(|link| link.target.as_str()),
        Some("https://example.invalid/report?q=1#top")
    );
    assert_eq!(
        paragraph.runs[2]
            .link
            .as_ref()
            .map(|link| link.target.as_str()),
        Some("mailto:reader@example.invalid")
    );

    let image = reopened.sections[0]
        .blocks
        .iter()
        .find_map(|block| match block {
            DocumentBlock::Image(image) => Some(image),
            _ => None,
        })
        .expect("reopened image block");
    assert_eq!(image.alt_text.as_deref(), Some("Accessible chart"));
    assert_eq!(image.description.as_deref(), Some("Quarterly chart"));
    assert_eq!(
        image.size,
        Some(CanvasSize {
            width_emu: 914_400,
            height_emu: 457_200,
        })
    );
    assert_eq!(
        reopened.media[&image.media].bytes, IMAGE_BYTES,
        "media bytes survive the canonical -> DOCX -> canonical path"
    );
    assert!(reopened.sections[0]
        .blocks
        .iter()
        .any(|block| matches!(block, DocumentBlock::PageBreak)));
}

#[test]
fn every_entry_names_the_unix_host_on_any_build_host() {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = output_path(&directory, "host.docx");
    write_docx(&sample_document(), &output).expect("DOCX write");
    crate::common::zip_hosts::assert_every_entry_names_the_unix_host(&output);
}

#[test]
fn written_picture_properties_match_their_drawings() {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = output_path(&directory, "pictures.docx");
    write_docx(&sample_document(), &output).expect("DOCX write");
    assert_picture_properties_match_drawings(&output, 1);
}

#[test]
fn unsupported_models_refuse_before_replacing_an_existing_destination() {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = output_path(&directory, "existing.docx");
    fs::write(&output, b"old complete output").expect("existing output");
    let before = fs::read(&output).expect("output before refusal");

    let mut invalid = sample_document();
    let link = match &mut invalid.sections[0].blocks[1] {
        DocumentBlock::Paragraph(paragraph) => paragraph.runs[1].link.as_mut().expect("link"),
        _ => unreachable!(),
    };
    link.target = "#".into();
    let error = write_docx(&invalid, &output).expect_err("empty fragment must refuse");
    assert_eq!(error.kind(), "unsupported-content");
    assert_eq!(fs::read(&output).expect("output after refusal"), before);

    let mut invalid_xml = sample_document();
    match &mut invalid_xml.sections[0].blocks[0] {
        DocumentBlock::Paragraph(paragraph) => paragraph.runs[0].text.push('\u{1}'),
        _ => unreachable!(),
    }
    let error = write_docx(&invalid_xml, &output).expect_err("XML control character must refuse");
    assert_eq!(error.kind(), "unsupported-content");
    assert_eq!(fs::read(&output).expect("output after XML refusal"), before);

    let leftovers = fs::read_dir(directory.path())
        .expect("directory after refusal")
        .map(|entry| {
            entry
                .expect("directory entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect::<Vec<_>>();
    assert_eq!(leftovers, ["existing.docx"]);
}

#[test]
fn fixed_page_source_geometry_refuses_until_pdf2_defines_a_reflow_mapping() {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = output_path(&directory, "fixed-page.docx");
    fs::write(&output, b"old complete output").expect("existing output");
    let before = fs::read(&output).expect("output before refusal");
    let mut document = sample_document();
    document.pages.push(DocumentPage {
        number: 1,
        canvas: CanvasSize {
            width_emu: 100,
            height_emu: 100,
        },
        rotation_degrees: 0,
        content: DocumentPageContent::Semantic(vec![PageElement {
            reading_order: 0,
            bounds: CanvasRect {
                x_emu: 0,
                y_emu: 0,
                width_emu: 10,
                height_emu: 10,
            },
            content: PageElementContent::Paragraph(paragraph("fixed source")),
        }]),
    });

    let error = write_docx(&document, &output).expect_err("PDF-2 mapping is not implemented");
    assert_eq!(error.kind(), "unsupported-content");
    assert_eq!(fs::read(&output).expect("output after refusal"), before);
}

#[test]
fn root_relationships_link_core_properties_with_the_package_type() {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = output_path(&directory, "core-properties-relationship.docx");
    write_docx(&sample_document(), &output).expect("write fixture");
    let mut archive = ZipArchive::new(fs::File::open(&output).expect("open package"))
        .expect("generated output is a ZIP");
    let mut rels = String::new();
    archive
        .by_name("_rels/.rels")
        .expect("root relationships part")
        .read_to_string(&mut rels)
        .expect("UTF-8 relationships");
    assert!(rels.contains(
        "Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\""
    ));
    assert!(!rels.contains("officeDocument/2006/relationships/metadata/core-properties"));
}
