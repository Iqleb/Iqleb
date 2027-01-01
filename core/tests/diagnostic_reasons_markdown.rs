use crate::common::reason_locales::assert_reasons;

use std::collections::{BTreeMap, BTreeSet};

use iqleb_core::rich_content::{
    diagnostic_reason_ids, read_markdown, write_markdown, CanvasSize, Document, DocumentBlock,
    DocumentPage, DocumentPageContent, DocumentSection, EmbeddedMedia, HeaderFooter,
    HeaderFooterId, HeaderFooterSet, HeadingLevel, Image, InlineImage, Link, ListItem, MediaId,
    Metadata, Paragraph, ParagraphAlignment, ParagraphStyle, Run, SimpleTable, TableCell, TableRow,
    TextDirection, TextStyle,
};

const UNREACHABLE_FROM_PUBLIC_API: [&str; 5] = [
    "markdown-ragged-table-padded",
    "markdown-unscoped-text",
    "markdown-definition-list-flattened",
    "markdown-script-formatting-plain",
    "markdown-inline-markup-orphaned",
];

const READER_CORPUS: [&str; 15] = [
    "---\ntitle: kept out\n---\n\nhard  \nbreak\n\n---\n\nnote[^1]\n\n[^1]: the note\n\n- [ ] task\n- item\n\n$x+1$ and ~~gone~~\n",
    "| a | b |\n|:--|--:|\n| 1 |\n",
    "[bad](javascript:alert) and ![pic](pic.png)\n",
    "```\ncode\n```\n\n> quoted\n",
    "<b>bold</b>\n",
    "para\n\n<div>block</div>\n",
    "- one\n  - two\n",
    "text\r\nwith\u{1}control\n",
    "| a |\n|---|\n| x | y |\n",
    "+++\ntitle = \"x\"\n+++\n\nbody\n",
    "1. first\n2. second\n",
    "plain\n",
    "- <!-- iqleb:page-break -->\n- b\n",
    "- <!-- note -->\n  text\n",
    "- 1\n  - 2\n    - 3\n      - 4\n        - 5\n          - 6\n            - 7\n              - 8\n                - 9\n                  - 10\n",
];

fn run(text: &str) -> Run {
    Run {
        text: text.into(),
        ..Run::default()
    }
}

fn styled(text: &str, style: TextStyle) -> Run {
    Run {
        text: text.into(),
        style,
        ..Run::default()
    }
}

fn paragraph(runs: Vec<Run>) -> Paragraph {
    Paragraph {
        runs,
        ..Paragraph::default()
    }
}

fn block(runs: Vec<Run>) -> DocumentBlock {
    DocumentBlock::Paragraph(paragraph(runs))
}

fn cell(paragraphs: Vec<Paragraph>) -> TableCell {
    TableCell { paragraphs }
}

fn table(rows: Vec<Vec<TableCell>>) -> DocumentBlock {
    DocumentBlock::Table(SimpleTable {
        rows: rows.into_iter().map(|cells| TableRow { cells }).collect(),
        ..SimpleTable::default()
    })
}

fn bold() -> TextStyle {
    TextStyle {
        bold: true,
        ..TextStyle::default()
    }
}

fn named(name: &str) -> TextStyle {
    TextStyle {
        name: Some(name.into()),
        ..TextStyle::default()
    }
}

fn canvas() -> CanvasSize {
    CanvasSize {
        width_emu: 100,
        height_emu: 100,
    }
}

fn image(media: &MediaId) -> Image {
    Image {
        media: media.clone(),
        alt_text: None,
        description: None,
        size: None,
        flip_horizontal: false,
        flip_vertical: false,
        rotation_degrees: 0,
    }
}

fn writer_document() -> Document {
    let media_id = MediaId("image-1".into());
    let header_id = HeaderFooterId("header-1".into());
    let first = DocumentSection {
        blocks: vec![
            DocumentBlock::Image(image(&media_id)),
            table(vec![]),
            table(vec![vec![]]),
            table(vec![vec![
                cell(vec![]),
                cell(vec![
                    paragraph(vec![run("one")]),
                    paragraph(vec![run("two")]),
                ]),
                cell(vec![Paragraph {
                    style: ParagraphStyle {
                        heading: Some(HeadingLevel::Level2),
                        ..ParagraphStyle::default()
                    },
                    runs: vec![run("head")],
                    list: None,
                    continues_item: None,
                }]),
                cell(vec![paragraph(vec![run("a\nb")])]),
            ]]),
            DocumentBlock::Paragraph(Paragraph {
                style: ParagraphStyle {
                    name: Some("Quote".into()),
                    alignment: ParagraphAlignment::Center,
                    direction: TextDirection::RightToLeft,
                    ..ParagraphStyle::default()
                },
                runs: vec![run("styled")],
                list: None,
                continues_item: None,
            }),
            DocumentBlock::Paragraph(Paragraph {
                list: Some(ListItem {
                    level: 0,
                    number: Some(1),
                    marker: "a.".into(),
                }),
                ..paragraph(vec![run("lettered")])
            }),
            block(vec![]),
            block(vec![run("trailing\n")]),
            block(vec![run("hard\nbreak")]),
            DocumentBlock::Paragraph(Paragraph {
                style: ParagraphStyle {
                    heading: Some(HeadingLevel::Level1),
                    ..ParagraphStyle::default()
                },
                runs: vec![run("head\nline")],
                list: None,
                continues_item: None,
            }),
            block(vec![
                styled("named", named("Emphasis")),
                styled(
                    "underlined",
                    TextStyle {
                        underline: true,
                        ..TextStyle::default()
                    },
                ),
                styled(
                    "direction",
                    TextStyle {
                        direction: Some(TextDirection::RightToLeft),
                        ..TextStyle::default()
                    },
                ),
                styled("a\nb", named("code")),
            ]),
            block(vec![styled("", named("code"))]),
            block(vec![
                run("x"),
                styled(" spaced ", bold()),
                run("y"),
                styled("!punct", bold()),
                run("z"),
            ]),
            block(vec![Run {
                text: "unsafe".into(),
                link: Some(Link {
                    target: "javascript:alert(1)".into(),
                    title: None,
                }),
                ..Run::default()
            }]),
            block(vec![Run {
                text: String::new(),
                image: Some(InlineImage {
                    alt_text: None,
                    description: None,
                }),
                ..Run::default()
            }]),
        ],
        headers: HeaderFooterSet {
            default: Some(header_id.clone()),
            ..HeaderFooterSet::default()
        },
        ..DocumentSection::default()
    };
    Document {
        metadata: Metadata {
            title: Some("Title".into()),
            ..Metadata::default()
        },
        media: BTreeMap::from([(
            media_id,
            EmbeddedMedia {
                media_type: "image/png".into(),
                bytes: vec![1, 2, 3],
            },
        )]),
        header_footers: BTreeMap::from([(header_id, HeaderFooter::default())]),
        sections: vec![
            first,
            DocumentSection {
                blocks: vec![block(vec![run("second section")])],
                ..DocumentSection::default()
            },
        ],
        pages: vec![DocumentPage {
            number: 1,
            canvas: canvas(),
            rotation_degrees: 0,
            content: DocumentPageContent::Semantic(vec![]),
        }],
        diagnostics: Vec::new(),
    }
}

#[test]
fn every_markdown_reason_has_matching_locale_text() {
    let mut seen = BTreeSet::new();
    for source in READER_CORPUS {
        let report = read_markdown(source).expect("markdown reads");
        assert_reasons(&report.document.diagnostics, &mut seen);
    }
    let report = write_markdown(&writer_document()).expect("markdown writes");
    assert_reasons(&report.diagnostics, &mut seen);
    let missing: Vec<_> = diagnostic_reason_ids()
        .into_iter()
        .filter(|id| id.starts_with("markdown-"))
        .filter(|id| !seen.contains(*id))
        .filter(|id| !UNREACHABLE_FROM_PUBLIC_API.contains(id))
        .collect();
    assert!(missing.is_empty(), "uncovered ids: {missing:?}");
}
