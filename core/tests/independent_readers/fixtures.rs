use iqleb_core::rich_content::{
    CanvasSize, Document, DocumentBlock, DocumentSection, EmbeddedMedia, HeaderFooter,
    HeaderFooterId, HeadingLevel, Image, Link, ListItem, MediaId, Paragraph, ParagraphStyle, Run,
    SimpleTable, TableCell, TableRow, TextDirection,
};

pub(super) fn run(text: &str) -> Run {
    Run {
        text: text.to_owned(),
        ..Run::default()
    }
}

pub(super) fn paragraph(text: &str) -> Paragraph {
    Paragraph {
        runs: vec![run(text)],
        ..Paragraph::default()
    }
}

pub(super) fn block(text: &str) -> DocumentBlock {
    DocumentBlock::Paragraph(paragraph(text))
}

pub(super) fn one_section(blocks: Vec<DocumentBlock>) -> Document {
    Document {
        sections: vec![DocumentSection {
            blocks,
            ..DocumentSection::default()
        }],
        ..Document::default()
    }
}

fn heading(text: &str, level: HeadingLevel) -> DocumentBlock {
    DocumentBlock::Paragraph(Paragraph {
        style: ParagraphStyle {
            heading: Some(level),
            ..ParagraphStyle::default()
        },
        runs: vec![run(text)],
        list: None,
        continues_item: None,
    })
}

pub(super) fn structure() -> Document {
    let linked = Paragraph {
        runs: vec![
            run("Read "),
            Run {
                text: "the page".to_owned(),
                link: Some(Link {
                    target: "https://example.org/page".to_owned(),
                    title: None,
                }),
                ..Run::default()
            },
            run(" now."),
        ],
        ..Paragraph::default()
    };
    one_section(vec![
        heading("Title", HeadingLevel::Level1),
        block("First paragraph."),
        heading("Section", HeadingLevel::Level2),
        DocumentBlock::Paragraph(linked),
        block("Last paragraph."),
    ])
}

fn item(level: u8, number: Option<u32>, marker: &str, text: &str) -> DocumentBlock {
    DocumentBlock::Paragraph(Paragraph {
        runs: vec![run(text)],
        list: Some(ListItem {
            level,
            number,
            marker: marker.to_owned(),
        }),
        ..Paragraph::default()
    })
}

pub(super) fn lists() -> Document {
    one_section(vec![
        item(0, None, "", "bullet one"),
        item(1, None, "", "bullet inner"),
        item(0, None, "", "bullet two"),
        block("between 1"),
        item(0, Some(1), "1.", "decimal one"),
        item(0, Some(2), "2.", "decimal two"),
        block("between 2"),
        item(0, Some(1), "a)", "letter a"),
        item(1, Some(1), "(i)", "roman inner i"),
        item(1, Some(2), "(ii)", "roman inner ii"),
        item(0, Some(2), "b)", "letter b"),
        block("between 3"),
        item(0, Some(1), "A.", "upper letter"),
        item(0, Some(2), "B.", "upper letter two"),
        block("between 4"),
        item(0, Some(1), "I.", "upper roman"),
        item(0, Some(2), "II.", "upper roman two"),
    ])
}

pub(super) fn bullets_and_decimals() -> Document {
    let mut document = lists();
    document.sections[0].blocks.truncate(6);
    document
}

pub(super) fn list_starting_at_three() -> Document {
    one_section(vec![
        item(0, Some(3), "3.", "third"),
        item(0, Some(4), "4.", "fourth"),
    ])
}

fn cell(texts: &[&str]) -> TableCell {
    TableCell {
        paragraphs: texts.iter().map(|text| paragraph(text)).collect(),
    }
}

pub(super) fn tables() -> Document {
    let grid = |rows: &[&[&[&str]]]| {
        DocumentBlock::Table(SimpleTable {
            rows: rows
                .iter()
                .map(|row| TableRow {
                    cells: row.iter().map(|texts| cell(texts)).collect(),
                })
                .collect(),
            ..SimpleTable::default()
        })
    };
    one_section(vec![
        block("before"),
        grid(&[
            &[&["h1"], &["h2"], &["h3"]],
            &[&["a1"], &["a2 first", "a2 second"], &["a3"]],
        ]),
        block("between"),
        grid(&[&[&["solo"]]]),
        block("after"),
    ])
}

pub(super) fn right_to_left() -> Document {
    let rtl = |text: &str| {
        DocumentBlock::Paragraph(Paragraph {
            runs: vec![run(text)],
            style: ParagraphStyle {
                direction: TextDirection::RightToLeft,
                ..ParagraphStyle::default()
            },
            list: None,
            continues_item: None,
        })
    };
    one_section(vec![
        block("left to right"),
        rtl("שלום עולם"),
        rtl("مرحبا بالعالم"),
        block("end"),
    ])
}

pub(super) fn page_break() -> Document {
    one_section(vec![
        block("page one"),
        DocumentBlock::PageBreak,
        block("page two"),
    ])
}

pub(super) const HEADER_TEXTS: [&str; 2] = ["Header alpha", "Header beta"];
pub(super) const FOOTER_TEXTS: [&str; 2] = ["Footer alpha", "Footer beta"];

pub(super) fn later_section_parts() -> Document {
    let id = |name: &str| Some(HeaderFooterId(name.to_owned()));
    let mut document = Document::default();
    for (name, text) in [
        ("h-alpha", HEADER_TEXTS[0]),
        ("h-beta", HEADER_TEXTS[1]),
        ("f-alpha", FOOTER_TEXTS[0]),
        ("f-beta", FOOTER_TEXTS[1]),
    ] {
        document.header_footers.insert(
            HeaderFooterId(name.to_owned()),
            HeaderFooter {
                paragraphs: vec![paragraph(text)],
            },
        );
    }
    let section = |body: &str, header: &str, footer: &str| {
        let mut section = DocumentSection {
            blocks: vec![block(body)],
            ..DocumentSection::default()
        };
        section.headers.default = id(header);
        section.footers.default = id(footer);
        section
    };
    document.sections = vec![
        section("body one", "h-alpha", "f-alpha"),
        section("body two", "h-beta", "f-beta"),
        section("body three", "h-alpha", "f-alpha"),
    ];
    document
}

pub(super) fn picture(png: &[u8]) -> Document {
    let media = MediaId("picture".to_owned());
    let mut document = one_section(vec![
        block("above"),
        DocumentBlock::Image(Image {
            media: media.clone(),
            alt_text: Some("a small picture".to_owned()),
            description: None,
            size: Some(CanvasSize {
                width_emu: 304_800,
                height_emu: 304_800,
            }),
            flip_horizontal: false,
            flip_vertical: false,
            rotation_degrees: 0,
        }),
        block("below"),
    ]);
    document.media.insert(
        media,
        EmbeddedMedia {
            media_type: "image/png".to_owned(),
            bytes: png.to_vec(),
        },
    );
    document
}
