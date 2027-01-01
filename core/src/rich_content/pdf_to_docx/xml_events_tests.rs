use super::*;

#[test]
fn reflow_budget_counts_the_xml_events_the_docx_writer_emits() {
    use super::super::{
        write_docx, CanvasSize, DocumentSection, EmbeddedMedia, HeadingLevel, Image, Link, MediaId,
        ParagraphAlignment, ParagraphStyle, RgbColor, SimpleTable, TableCell, TableRow,
        TextDirection, TextStyle,
    };

    let plain = |text: &str| Paragraph {
        runs: vec![Run {
            text: text.into(),
            ..Run::default()
        }],
        ..Paragraph::default()
    };
    let media = MediaId("picture".into());
    let blocks = vec![
        DocumentBlock::Paragraph(Paragraph {
            style: ParagraphStyle {
                heading: Some(HeadingLevel::Level1),
                alignment: ParagraphAlignment::Center,
                direction: TextDirection::RightToLeft,
                ..ParagraphStyle::default()
            },
            runs: vec![
                Run {
                    text: "R&D <\"quoted\"> it's\tnext\n\nline\t".into(),
                    style: TextStyle {
                        name: Some("Emphasis".into()),
                        bold: true,
                        italic: true,
                        underline: true,
                        strikethrough: true,
                        font_family: Some("Noto Sans".into()),
                        font_size_half_points: Some(24),
                        color: Some(RgbColor {
                            red: 1,
                            green: 2,
                            blue: 3,
                        }),
                        direction: Some(TextDirection::RightToLeft),
                    },
                    link: Some(Link {
                        target: "https://example.invalid/".into(),
                        title: Some("Example & title".into()),
                    }),
                    image: None,
                },
                Run {
                    text: " spaced ".into(),
                    style: TextStyle {
                        direction: Some(TextDirection::LeftToRight),
                        ..TextStyle::default()
                    },
                    link: None,
                    image: None,
                },
            ],
            list: None,
            continues_item: None,
        }),
        DocumentBlock::Paragraph(Paragraph {
            style: ParagraphStyle {
                name: Some("Body".into()),
                ..ParagraphStyle::default()
            },
            runs: vec![Run::default()],
            list: None,
            continues_item: None,
        }),
        DocumentBlock::Table(SimpleTable {
            rows: vec![
                TableRow {
                    cells: vec![
                        TableCell {
                            paragraphs: vec![plain("A1"), plain("&")],
                        },
                        TableCell {
                            paragraphs: vec![plain("B1")],
                        },
                    ],
                },
                TableRow {
                    cells: vec![
                        TableCell {
                            paragraphs: vec![plain("A2")],
                        },
                        TableCell {
                            paragraphs: vec![plain("")],
                        },
                    ],
                },
            ],
            ..SimpleTable::default()
        }),
        DocumentBlock::Table(SimpleTable {
            rows: vec![TableRow {
                cells: vec![TableCell {
                    paragraphs: vec![plain("C1")],
                }],
            }],
            list_level: Some(1),
            ..SimpleTable::default()
        }),
        DocumentBlock::Table(SimpleTable {
            rows: vec![TableRow {
                cells: vec![TableCell {
                    paragraphs: vec![plain("D1")],
                }],
            }],
            list_level: Some(0),
            ..SimpleTable::default()
        }),
        DocumentBlock::Image(Image {
            media: media.clone(),
            alt_text: Some("Alt & text".into()),
            description: None,
            size: Some(CanvasSize {
                width_emu: 914_400,
                height_emu: 457_200,
            }),
            flip_horizontal: false,
            flip_vertical: false,
            rotation_degrees: 0,
        }),
        DocumentBlock::PageBreak,
        DocumentBlock::Paragraph(plain("End")),
    ];
    let document = Document {
        media: std::collections::BTreeMap::from([(
            media,
            EmbeddedMedia {
                media_type: "image/png".into(),
                bytes: vec![
                    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49,
                    0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06,
                    0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44,
                    0x41, 0x54, 0x08, 0x1d, 0x63, 0xf8, 0xcf, 0xc0, 0x00, 0x00, 0x03, 0x01, 0x01,
                    0x00, 0xc9, 0xfe, 0x92, 0xef, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44,
                    0xae, 0x42, 0x60, 0x82,
                ],
            },
        )]),
        sections: vec![DocumentSection {
            blocks,
            ..DocumentSection::default()
        }],
        ..Document::default()
    };

    let mut budget = ReflowBudget::new(&document).expect("budget");
    for block in &document.sections[0].blocks {
        match block {
            DocumentBlock::Paragraph(paragraph) => budget.paragraph(paragraph),
            DocumentBlock::Table(table) => budget.table(table),
            DocumentBlock::Image(_) => budget.image(),
            DocumentBlock::PageBreak => budget.page_break(),
        }
        .expect("within the reflow budget");
    }

    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("events.docx");
    write_docx(&document, &path).expect("write DOCX");
    let mut archive =
        zip::ZipArchive::new(std::fs::File::open(&path).expect("open DOCX")).expect("DOCX package");
    let mut xml = Vec::new();
    std::io::Read::read_to_end(
        &mut archive.by_name("word/document.xml").expect("document part"),
        &mut xml,
    )
    .expect("read document part");
    let mut reader = quick_xml::Reader::from_reader(xml.as_slice());
    let mut buffer = Vec::new();
    let mut written = 0;
    while !matches!(
        reader
            .read_event_into(&mut buffer)
            .expect("well-formed XML"),
        quick_xml::events::Event::Eof
    ) {
        written += 1;
        buffer.clear();
    }
    assert_eq!(budget.xml_events, written);
}
