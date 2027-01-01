use super::*;
use crate::rich_content::{
    CanvasRect, CanvasSize, DocumentSection, Image, MediaId, PageElement, Run, TableCell, TableRow,
    TextStyle,
};

fn paragraph(text: &str) -> Paragraph {
    Paragraph {
        runs: vec![Run {
            text: text.into(),
            style: TextStyle::default(),
            link: None,
            image: None,
        }],
        ..Paragraph::default()
    }
}

fn flow(blocks: Vec<DocumentBlock>) -> Document {
    Document {
        sections: vec![DocumentSection {
            blocks,
            ..DocumentSection::default()
        }],
        ..Document::default()
    }
}

fn total_chars(blocks: &[PreviewBlock]) -> usize {
    blocks.iter().map(|block| block.text.chars().count()).sum()
}

#[test]
fn the_preview_stops_at_the_block_limit() {
    let document = flow(
        (0..200)
            .map(|i| DocumentBlock::Paragraph(paragraph(&format!("Paragraph {i}"))))
            .collect(),
    );

    let preview = document_preview_cut(&document, &[]).0;

    assert_eq!(preview.len(), MAX_PREVIEW_BLOCKS);
    assert_eq!(preview[79].text, "Paragraph 79");
}

#[test]
fn the_preview_truncates_its_last_block_at_the_character_limit() {
    let long = "word ".repeat(1_000);
    let document = flow(
        (0..10)
            .map(|_| DocumentBlock::Paragraph(paragraph(&long)))
            .collect(),
    );

    let preview = document_preview_cut(&document, &[]).0;

    assert_eq!(preview.len(), 4);
    assert_eq!(total_chars(&preview), MAX_PREVIEW_CHARS);
    assert!(preview[3].text.ends_with("word wo…"));
}

#[test]
fn truncation_drops_whitespace_before_the_ellipsis() {
    let text = format!("{} tail", "a".repeat(MAX_PREVIEW_CHARS - 2));
    let document = flow(vec![DocumentBlock::Paragraph(paragraph(&text))]);

    let preview = document_preview_cut(&document, &[]).0;

    assert_eq!(
        preview[0].text,
        format!("{}…", "a".repeat(MAX_PREVIEW_CHARS - 2))
    );
}

#[test]
fn truncation_keeps_whole_characters() {
    let document = flow(vec![DocumentBlock::Paragraph(paragraph(
        &"ß".repeat(MAX_PREVIEW_CHARS * 2),
    ))]);

    let preview = document_preview_cut(&document, &[]).0;

    assert_eq!(preview.len(), 1);
    assert_eq!(preview[0].text.chars().count(), MAX_PREVIEW_CHARS);
    assert!(preview[0].text.ends_with("ß…"));
}

#[test]
fn a_block_with_no_room_left_is_dropped() {
    let document = flow(vec![
        DocumentBlock::Paragraph(paragraph(&"a".repeat(MAX_PREVIEW_CHARS))),
        DocumentBlock::Paragraph(paragraph("dropped")),
    ]);

    let preview = document_preview_cut(&document, &[]).0;

    assert_eq!(preview.len(), 1);
    assert_eq!(total_chars(&preview), MAX_PREVIEW_CHARS);
}

#[test]
fn headings_styles_tables_and_roles_become_block_kinds() {
    let mut heading = paragraph("Title");
    heading.style.heading = Some(HeadingLevel::Level2);
    let mut quote = paragraph("Quoted");
    quote.style.name = Some("Intense Quote".into());
    let mut list = paragraph("Item");
    list.style.name = Some("List Paragraph".into());
    let table = SimpleTable {
        rows: vec![TableRow {
            cells: vec![
                TableCell {
                    paragraphs: vec![paragraph("a"), paragraph("b")],
                },
                TableCell {
                    paragraphs: vec![paragraph("c")],
                },
            ],
        }],
        ..SimpleTable::default()
    };
    let document = flow(vec![
        DocumentBlock::Paragraph(heading),
        DocumentBlock::Paragraph(paragraph("   ")),
        DocumentBlock::Paragraph(quote),
        DocumentBlock::Paragraph(list),
        DocumentBlock::Table(table),
        DocumentBlock::PageBreak,
        DocumentBlock::Paragraph(paragraph("nested")),
    ]);
    let roles = [(PreviewBlockKind::ListItem, Some(2)); 7];

    let kinds: Vec<_> = document_preview_cut(&document, &[])
        .0
        .into_iter()
        .map(|block| (block.kind, block.level, block.text))
        .collect();
    assert_eq!(
        kinds,
        [
            (PreviewBlockKind::Heading, Some(2), "Title".into()),
            (PreviewBlockKind::Quote, None, "Quoted".into()),
            (PreviewBlockKind::ListItem, None, "Item".into()),
            (PreviewBlockKind::TableRow, None, "a b\tc".into()),
            (PreviewBlockKind::Paragraph, None, "nested".into()),
        ]
    );
    let with_roles = document_preview_cut(&document, &roles).0;
    assert_eq!(with_roles[0].kind, PreviewBlockKind::Heading);
    assert_eq!(
        (with_roles[4].kind, with_roles[4].level),
        (PreviewBlockKind::ListItem, Some(2))
    );
}

#[test]
fn a_page_without_text_becomes_an_image_page() {
    let image = Image {
        media: MediaId("page-2".into()),
        alt_text: None,
        description: None,
        size: None,
        flip_horizontal: false,
        flip_vertical: false,
        rotation_degrees: 0,
    };
    let text_page = DocumentPage {
        number: 1,
        canvas: CanvasSize {
            width_emu: 1,
            height_emu: 1,
        },
        rotation_degrees: 0,
        content: DocumentPageContent::Semantic(vec![PageElement {
            reading_order: 0,
            bounds: CanvasRect {
                x_emu: 0,
                y_emu: 0,
                width_emu: 1,
                height_emu: 1,
            },
            content: PageElementContent::Paragraph(paragraph("Page one")),
        }]),
    };
    let scanned = DocumentPage {
        number: 2,
        content: DocumentPageContent::ImageFallback(image),
        ..text_page.clone()
    };
    let document = Document {
        pages: vec![text_page, scanned],
        ..Document::default()
    };

    let preview = document_preview_cut(&document, &[]).0;

    assert_eq!(
        preview,
        [
            PreviewBlock {
                kind: PreviewBlockKind::Paragraph,
                level: None,
                page: Some(1),
                text: "Page one".into(),
            },
            PreviewBlock {
                kind: PreviewBlockKind::ImagePage,
                level: None,
                page: Some(2),
                text: String::new(),
            },
        ]
    );
}

fn picture(alt_text: Option<&str>, description: Option<&str>) -> Image {
    Image {
        media: MediaId("picture".into()),
        alt_text: alt_text.map(str::to_owned),
        description: description.map(str::to_owned),
        size: None,
        flip_horizontal: false,
        flip_vertical: false,
        rotation_degrees: 0,
    }
}

fn page_of(number: u32, contents: Vec<PageElementContent>) -> DocumentPage {
    DocumentPage {
        number,
        canvas: CanvasSize {
            width_emu: 1,
            height_emu: 1,
        },
        rotation_degrees: 0,
        content: DocumentPageContent::Semantic(
            contents
                .into_iter()
                .map(|content| PageElement {
                    reading_order: 0,
                    bounds: CanvasRect {
                        x_emu: 0,
                        y_emu: 0,
                        width_emu: 1,
                        height_emu: 1,
                    },
                    content,
                })
                .collect(),
        ),
    }
}

fn kinds_and_texts(blocks: &[PreviewBlock]) -> Vec<(PreviewBlockKind, &str)> {
    blocks
        .iter()
        .map(|block| (block.kind, block.text.as_str()))
        .collect()
}

#[test]
fn a_picture_with_alternative_text_becomes_a_picture_block_in_reading_order() {
    let document = flow(vec![
        DocumentBlock::Paragraph(paragraph("Before")),
        DocumentBlock::Image(picture(Some("  A chart of sales  "), Some("ignored"))),
        DocumentBlock::Image(picture(None, Some("Described"))),
        DocumentBlock::Image(picture(None, None)),
        DocumentBlock::Image(picture(Some("   "), None)),
        DocumentBlock::Paragraph(paragraph("After")),
    ]);

    let preview = document_preview_cut(&document, &[]).0;

    assert_eq!(
        kinds_and_texts(&preview),
        [
            (PreviewBlockKind::Paragraph, "Before"),
            (PreviewBlockKind::Image, "A chart of sales"),
            (PreviewBlockKind::Image, "Described"),
            (PreviewBlockKind::Paragraph, "After"),
        ]
    );
    assert_eq!((preview[1].level, preview[1].page), (None, None));
}

#[test]
fn a_page_picture_carries_its_page_and_a_page_of_pictures_alone_stays_an_image_page() {
    let document = Document {
        pages: vec![
            page_of(
                1,
                vec![
                    PageElementContent::Image(picture(Some("Logo"), None)),
                    PageElementContent::Paragraph(paragraph("Text")),
                ],
            ),
            page_of(
                2,
                vec![PageElementContent::Image(picture(Some("Scan"), None))],
            ),
        ],
        ..Document::default()
    };

    let preview = document_preview_cut(&document, &[]).0;

    assert_eq!(
        preview
            .iter()
            .map(|block| (block.kind, block.page, block.text.as_str()))
            .collect::<Vec<_>>(),
        [
            (PreviewBlockKind::Image, Some(1), "Logo"),
            (PreviewBlockKind::Paragraph, Some(1), "Text"),
            (PreviewBlockKind::ImagePage, Some(2), ""),
        ]
    );
}

fn paragraphs(count: usize) -> Document {
    flow(
        (0..count)
            .map(|i| DocumentBlock::Paragraph(paragraph(&format!("Paragraph {i}"))))
            .collect(),
    )
}

#[test]
fn a_preview_that_holds_the_whole_document_is_not_cut() {
    for document in [
        Document::default(),
        paragraphs(1),
        paragraphs(MAX_PREVIEW_BLOCKS),
        flow(vec![DocumentBlock::Paragraph(paragraph(
            &"a".repeat(MAX_PREVIEW_CHARS),
        ))]),
    ] {
        let (preview, cut) = document_preview_cut(&document, &[]);
        assert!(!cut, "{} blocks", preview.len());
    }
}

#[test]
fn a_preview_stopped_by_the_block_limit_is_cut() {
    let (preview, cut) = document_preview_cut(&paragraphs(MAX_PREVIEW_BLOCKS + 1), &[]);

    assert_eq!(preview.len(), MAX_PREVIEW_BLOCKS);
    assert!(cut);
}

#[test]
fn a_preview_stopped_by_the_character_limit_is_cut() {
    let shortened = flow(vec![DocumentBlock::Paragraph(paragraph(
        &"a".repeat(MAX_PREVIEW_CHARS + 1),
    ))]);
    let dropped = flow(vec![
        DocumentBlock::Paragraph(paragraph(&"a".repeat(MAX_PREVIEW_CHARS))),
        DocumentBlock::Paragraph(paragraph("dropped")),
    ]);

    for document in [shortened, dropped] {
        let (preview, cut) = document_preview_cut(&document, &[]);
        assert_eq!(preview.len(), 1);
        assert!(cut);
    }
}

#[test]
fn captioned_pictures_do_not_use_the_budget_of_the_readable_text() {
    let long = "a".repeat(MAX_PREVIEW_CHARS);
    let mut blocks: Vec<_> = (0..100)
        .map(|_| DocumentBlock::Image(picture(Some(&long), None)))
        .collect();
    blocks.push(DocumentBlock::Paragraph(paragraph("Readable")));
    blocks.push(DocumentBlock::Image(picture(Some("Last"), None)));

    let (preview, cut) = document_preview_cut(&flow(blocks), &[]);

    assert_eq!(preview.len(), MAX_PREVIEW_IMAGES + 1);
    assert_eq!(preview[0].text.chars().count(), MAX_PREVIEW_IMAGE_CHARS);
    assert_eq!(
        kinds_and_texts(&preview[MAX_PREVIEW_IMAGES..]),
        [(PreviewBlockKind::Paragraph, "Readable")]
    );
    assert!(!cut);
}

#[test]
fn pictures_beside_a_full_preview_leave_every_readable_block() {
    let mut blocks = vec![DocumentBlock::Image(picture(Some("First"), None))];
    blocks.extend(
        (0..MAX_PREVIEW_BLOCKS).map(|i| DocumentBlock::Paragraph(paragraph(&format!("P{i}")))),
    );
    let whole = flow(blocks.clone());
    blocks.push(DocumentBlock::Paragraph(paragraph("over")));

    let (preview, cut) = document_preview_cut(&whole, &[]);
    assert_eq!(preview.len(), MAX_PREVIEW_BLOCKS + 1);
    assert!(!cut);
    let (preview, cut) = document_preview_cut(&flow(blocks), &[]);
    assert_eq!(preview.len(), MAX_PREVIEW_BLOCKS + 1);
    assert!(cut);
}

#[test]
fn pictures_after_the_last_readable_block_do_not_make_a_preview_cut() {
    let mut blocks: Vec<_> = (0..MAX_PREVIEW_BLOCKS)
        .map(|i| DocumentBlock::Paragraph(paragraph(&format!("P{i}"))))
        .collect();
    blocks.push(DocumentBlock::Image(picture(Some("Trailing"), None)));
    let whole = flow(blocks.clone());
    blocks.push(DocumentBlock::Paragraph(paragraph("over")));

    assert!(!document_preview_cut(&whole, &[]).1);
    assert!(document_preview_cut(&flow(blocks), &[]).1);
}
