use super::support::*;
use iqleb_core::rich_content::{
    DocumentBlock, HeaderFooter, HeaderFooterId, HeadingLevel, ListItem, ParagraphAlignment,
    ParagraphStyle, RgbColor, SimpleTable, TableCell, TableRow, TextDirection, TextStyle,
};

#[test]
fn inline_styles_survive_a_round_trip() {
    let style = TextStyle {
        bold: true,
        italic: true,
        underline: true,
        strikethrough: true,
        font_family: Some("Liberation Serif".to_owned()),
        font_size_half_points: Some(29),
        color: Some(RgbColor {
            red: 1,
            green: 2,
            blue: 3,
        }),
        ..TextStyle::default()
    };
    let bold = TextStyle {
        bold: true,
        ..TextStyle::default()
    };
    let document = document(vec![DocumentBlock::Paragraph(
        iqleb_core::rich_content::Paragraph {
            runs: vec![
                run("plain "),
                styled("bold", bold.clone()),
                run(" "),
                styled("everything", style.clone()),
            ],
            ..Default::default()
        },
    )]);
    let reopened = roundtrip(&document);
    let runs = &paragraphs(&reopened)[0].runs;
    assert_eq!(runs.len(), 4);
    assert_eq!(runs[1].style, bold);
    assert_eq!(runs[3].style, style);
    assert_eq!(texts(&reopened), ["plain bold everything"]);
}

#[test]
fn headings_alignment_and_direction_survive_a_round_trip() {
    let centered = iqleb_core::rich_content::Paragraph {
        style: ParagraphStyle {
            alignment: ParagraphAlignment::Center,
            ..ParagraphStyle::default()
        },
        runs: vec![run("middle")],
        list: None,
        continues_item: None,
    };
    let rtl = iqleb_core::rich_content::Paragraph {
        style: ParagraphStyle {
            alignment: ParagraphAlignment::End,
            direction: TextDirection::RightToLeft,
            ..ParagraphStyle::default()
        },
        runs: vec![run("end")],
        list: None,
        continues_item: None,
    };
    let document = document(vec![
        DocumentBlock::Paragraph(heading("One", HeadingLevel::Level1)),
        DocumentBlock::Paragraph(heading("Six", HeadingLevel::Level6)),
        DocumentBlock::Paragraph(centered),
        DocumentBlock::Paragraph(rtl),
    ]);
    let reopened = roundtrip(&document);
    let paragraphs = paragraphs(&reopened);
    assert_eq!(paragraphs[0].style.heading, Some(HeadingLevel::Level1));
    assert_eq!(paragraphs[1].style.heading, Some(HeadingLevel::Level6));
    assert_eq!(paragraphs[2].style.alignment, ParagraphAlignment::Center);
    assert_eq!(paragraphs[3].style.alignment, ParagraphAlignment::End);
    assert_eq!(paragraphs[3].style.direction, TextDirection::RightToLeft);
}

#[test]
fn whitespace_survives_a_round_trip() {
    let cases = [
        " leading",
        "trailing ",
        "a  b",
        "a   b",
        "\ttab",
        "a\tb",
        "line\nbreak",
        "  ",
        "x \n y",
        "a \t b",
        "",
    ];
    let document = document(cases.iter().map(|case| block(case)).collect());
    let reopened = roundtrip(&document);
    assert_eq!(texts(&reopened), cases);
}

#[test]
fn whitespace_across_run_boundaries_is_kept() {
    let bold = TextStyle {
        bold: true,
        ..TextStyle::default()
    };
    let document = document(vec![DocumentBlock::Paragraph(
        iqleb_core::rich_content::Paragraph {
            runs: vec![run("a "), styled(" b", bold), run("  ")],
            ..Default::default()
        },
    )]);
    assert_eq!(texts(&roundtrip(&document)), ["a  b  "]);
}

#[test]
fn unicode_right_to_left_and_emoji_text_survive_a_round_trip() {
    let cases = [
        "مرحبا بالعالم 123",
        "שלום עולם",
        "日本語 😀 Ünïcode e\u{301}",
        "a & b < c > d \" e ' f",
    ];
    let mut document = document(cases.iter().map(|case| block(case)).collect());
    if let DocumentBlock::Paragraph(first) = &mut document.sections[0].blocks[0] {
        first.style.direction = TextDirection::RightToLeft;
    }
    let reopened = roundtrip(&document);
    assert_eq!(texts(&reopened), cases);
    let paragraphs = paragraphs(&reopened);
    assert_eq!(paragraphs[0].style.direction, TextDirection::RightToLeft);
    assert_eq!(paragraphs[2].style.direction, TextDirection::LeftToRight);
}

#[test]
fn only_inert_links_are_written_and_the_rest_are_reported() {
    let document = document(vec![DocumentBlock::Paragraph(
        iqleb_core::rich_content::Paragraph {
            runs: vec![
                linked("web", "https://example.com/?a=1&b=2"),
                run(" "),
                linked("mail", "mailto:a@example.com"),
                run(" "),
                linked("jump", "#Intro"),
                run(" "),
                linked("bad", "javascript:alert(1)"),
                run(" "),
                linked("local", "file:///etc/passwd"),
            ],
            ..Default::default()
        },
    )]);
    let report = written(&document);
    let reopened = reopen(&report.bytes);
    let targets: Vec<_> = paragraphs(&reopened)[0]
        .runs
        .iter()
        .filter_map(|run| run.link.as_ref().map(|link| link.target.as_str()))
        .collect();
    assert_eq!(
        targets,
        [
            "https://example.com/?a=1&b=2",
            "mailto:a@example.com",
            "#Intro"
        ]
    );
    assert_eq!(texts(&reopened), ["web mail jump bad local"]);
    assert_eq!(report.diagnostics.len(), 2);
    assert_eq!(report.diagnostics[0].construct, "link target");
    assert!(report.diagnostics[0].message.starts_with("2 "));
}

fn item(level: u8, number: Option<u32>, text: &str) -> DocumentBlock {
    let marker = number.map_or_else(|| "\u{2022}".to_owned(), |number| format!("{number}."));
    DocumentBlock::Paragraph(iqleb_core::rich_content::Paragraph {
        runs: vec![run(text)],
        list: Some(ListItem {
            level,
            number,
            marker,
        }),
        ..Default::default()
    })
}

#[test]
fn nested_bullet_and_numbered_lists_survive_a_round_trip() {
    let document = document(vec![
        item(0, None, "bullet"),
        item(1, None, "inner"),
        item(0, None, "second"),
        block("between"),
        item(0, Some(4), "four"),
        item(1, Some(1), "inner one"),
        item(0, Some(5), "five"),
        item(0, Some(9), "nine"),
    ]);
    let reopened = roundtrip(&document);
    let shape: Vec<_> = paragraphs(&reopened)
        .into_iter()
        .map(|paragraph| {
            (
                paragraph
                    .list
                    .as_ref()
                    .map(|item| (item.level, item.number)),
                text(paragraph),
            )
        })
        .collect();
    assert_eq!(
        shape,
        [
            (Some((0, None)), "bullet".to_owned()),
            (Some((1, None)), "inner".to_owned()),
            (Some((0, None)), "second".to_owned()),
            (None, "between".to_owned()),
            (Some((0, Some(4))), "four".to_owned()),
            (Some((1, Some(1))), "inner one".to_owned()),
            (Some((0, Some(5))), "five".to_owned()),
            (Some((0, Some(9))), "nine".to_owned()),
        ]
    );
}

#[test]
fn a_list_that_starts_deeper_than_level_zero_keeps_its_level() {
    let document = document(vec![item(2, None, "deep")]);
    let reopened = roundtrip(&document);
    assert_eq!(
        paragraphs(&reopened)[0]
            .list
            .as_ref()
            .map(|item| item.level),
        Some(2)
    );
}

#[test]
fn unrepresentable_numbered_markers_are_written_as_decimals_and_reported() {
    let lettered = DocumentBlock::Paragraph(iqleb_core::rich_content::Paragraph {
        runs: vec![run("a")],
        list: Some(ListItem {
            level: 0,
            number: Some(1),
            marker: "a b c d e f g h i j k)".to_owned(),
        }),
        ..Default::default()
    });
    let report = written(&document(vec![lettered]));
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].construct, "list marker format");
}

fn cell(text: &str) -> TableCell {
    TableCell {
        paragraphs: vec![paragraph(text)],
    }
}

#[test]
fn tables_survive_a_round_trip() {
    let table = SimpleTable {
        rows: vec![
            TableRow {
                cells: vec![cell("Name"), cell("Qty")],
            },
            TableRow {
                cells: vec![cell("Ünï ١٢٣"), cell("")],
            },
            TableRow {
                cells: vec![
                    TableCell {
                        paragraphs: vec![paragraph("two"), paragraph("paragraphs")],
                    },
                    cell("x"),
                ],
            },
        ],
        ..SimpleTable::default()
    };
    let document = document(vec![
        block("before"),
        DocumentBlock::Table(table.clone()),
        block("after"),
    ]);
    let reopened = roundtrip(&document);
    let DocumentBlock::Table(read) = &blocks(&reopened)[1] else {
        panic!("a table block")
    };
    let cells: Vec<Vec<Vec<String>>> = read
        .rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| cell.paragraphs.iter().map(text).collect())
                .collect()
        })
        .collect();
    assert_eq!(
        cells,
        [
            vec![vec!["Name".to_owned()], vec!["Qty".to_owned()]],
            vec![vec!["Ünï ١٢٣".to_owned()], vec![String::new()]],
            vec![
                vec!["two".to_owned(), "paragraphs".to_owned()],
                vec!["x".to_owned()]
            ],
        ]
    );
    assert_eq!(texts(&reopened), ["before", "after"]);
}

#[test]
fn a_table_inside_a_list_item_keeps_its_list_level() {
    let table = SimpleTable {
        rows: vec![TableRow {
            cells: vec![cell("t")],
        }],
        list_level: Some(0),
        ..SimpleTable::default()
    };
    let document = document(vec![item(0, None, "item"), DocumentBlock::Table(table)]);
    let reopened = roundtrip(&document);
    let DocumentBlock::Table(read) = &blocks(&reopened)[1] else {
        panic!("a table block")
    };
    assert_eq!(read.list_level, Some(0));
}

#[test]
fn page_breaks_survive_a_round_trip() {
    let document = document(vec![
        block("one"),
        DocumentBlock::PageBreak,
        block("two"),
        DocumentBlock::PageBreak,
        DocumentBlock::PageBreak,
        block("three"),
    ]);
    let reopened = roundtrip(&document);
    let shape: Vec<_> = blocks(&reopened)
        .iter()
        .map(|block| match block {
            DocumentBlock::PageBreak => "break".to_owned(),
            DocumentBlock::Paragraph(paragraph) => text(paragraph),
            _ => "other".to_owned(),
        })
        .collect();
    assert_eq!(
        shape,
        ["one", "break", "two", "break", "", "break", "three"]
    );
}

#[test]
fn headers_footers_and_metadata_survive_a_round_trip() {
    let mut document = document(vec![block("body")]);
    let header = HeaderFooterId("h".to_owned());
    let footer = HeaderFooterId("f".to_owned());
    document.header_footers.insert(
        header.clone(),
        HeaderFooter {
            paragraphs: vec![paragraph("Top line")],
        },
    );
    document.header_footers.insert(
        footer.clone(),
        HeaderFooter {
            paragraphs: vec![paragraph("Page footer")],
        },
    );
    document.sections[0].headers.default = Some(header);
    document.sections[0].footers.default = Some(footer);
    document.metadata.title = Some("A title & more".to_owned());
    document.metadata.authors = vec!["Ada".to_owned()];
    document.metadata.keywords = vec!["one".to_owned(), "two".to_owned()];
    document.metadata.language = Some("ar".to_owned());
    document.metadata.subject = Some("Subject".to_owned());
    document.metadata.description = Some("Description".to_owned());
    let reopened = roundtrip(&document);
    let section = &reopened.sections[0];
    let header = &reopened.header_footers[section.headers.default.as_ref().expect("header")];
    let footer = &reopened.header_footers[section.footers.default.as_ref().expect("footer")];
    assert_eq!(text(&header.paragraphs[0]), "Top line");
    assert_eq!(text(&footer.paragraphs[0]), "Page footer");
    assert_eq!(reopened.metadata, document.metadata);
    assert_eq!(texts(&reopened), ["body"]);
}

#[test]
fn an_empty_document_is_a_valid_odt() {
    let reopened = roundtrip(&iqleb_core::rich_content::Document::default());
    assert!(reopened.sections[0].blocks.is_empty());
    let reopened = roundtrip(&document(vec![block("")]));
    assert_eq!(texts(&reopened), [""]);
}

#[test]
fn xml_invalid_control_characters_are_dropped_and_reported() {
    let report = written(&document(vec![block("a\u{1}b\u{1}c")]));
    let reopened = reopen(&report.bytes);
    assert_eq!(texts(&reopened), ["abc"]);
    assert_eq!(report.diagnostics.len(), 1);
    assert!(report.diagnostics[0].message.starts_with("2 occurrences"));
}

#[test]
fn named_paragraph_styles_survive_a_round_trip() {
    let named = iqleb_core::rich_content::Paragraph {
        style: ParagraphStyle {
            name: Some("Iqleb code".to_owned()),
            ..ParagraphStyle::default()
        },
        runs: vec![run("let x = 1;")],
        list: None,
        continues_item: None,
    };
    let reopened = roundtrip(&document(vec![DocumentBlock::Paragraph(named)]));
    assert_eq!(
        paragraphs(&reopened)[0].style.name.as_deref(),
        Some("Iqleb code")
    );
}

#[test]
fn a_large_document_round_trips_in_order() {
    let blocks: Vec<_> = (0..2_000)
        .map(|index| block(&format!("paragraph {index}")))
        .collect();
    let reopened = roundtrip(&document(blocks));
    let texts = texts(&reopened);
    assert_eq!(texts.len(), 2_000);
    assert_eq!(texts[1_999], "paragraph 1999");
}
