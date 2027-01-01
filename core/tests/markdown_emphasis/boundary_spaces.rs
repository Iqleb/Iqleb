use super::super::markdown_support::{
    heading_document, paragraph, paragraph_text, plain_run, styled, table_document,
};
use iqleb_core::rich_content::{
    read_markdown, write_markdown, Document, DocumentBlock, DocumentSection, HeadingLevel,
    SimpleTable, TableCell, TableRow,
};

#[test]
fn plain_boundary_spaces_survive_markdown() {
    for text in [
        "one  two",
        "    four",
        " one",
        "  two",
        "   three",
        "tail ",
        "tail  ",
        "\tlead",
        "x\ty\t",
        "\u{a0}nb\u{a0}",
        "x\t",
        "a\t ",
    ] {
        let document = Document {
            sections: vec![DocumentSection {
                blocks: vec![DocumentBlock::Paragraph(paragraph(text))],
                ..DocumentSection::default()
            }],
            ..Document::default()
        };
        let written = write_markdown(&document).unwrap();
        let reread = read_markdown(&written.markdown).unwrap();
        let DocumentBlock::Paragraph(p) = &reread.document.sections[0].blocks[0] else {
            panic!("paragraph expected")
        };
        assert_eq!(paragraph_text(p), text);
    }
}

const BOUNDARY_TEXTS: [&str; 10] = [
    " lead",
    "trail ",
    " both ",
    "  two  ",
    "    four",
    "a  b",
    "\tlead",
    "\u{a0}nb\u{a0}",
    "a | b ",
    "x\ty\t",
];

#[test]
fn heading_boundary_spaces_survive_markdown() {
    for text in BOUNDARY_TEXTS {
        let written = write_markdown(&heading_document(vec![plain_run(text)])).unwrap();
        let reread = read_markdown(&written.markdown).unwrap();
        let DocumentBlock::Paragraph(p) = &reread.document.sections[0].blocks[0] else {
            panic!("heading expected in {:?}", written.markdown)
        };
        assert_eq!(p.style.heading, Some(HeadingLevel::Level1));
        assert_eq!(paragraph_text(p), text, "{:?}", written.markdown)
    }
}

#[test]
fn table_cell_boundary_spaces_survive_markdown() {
    for text in BOUNDARY_TEXTS.into_iter().chain(["   ", " ", ""]) {
        let document = Document {
            sections: vec![DocumentSection {
                blocks: vec![DocumentBlock::Table(SimpleTable {
                    rows: vec![
                        TableRow {
                            cells: vec![TableCell {
                                paragraphs: vec![paragraph(text)],
                            }],
                        },
                        TableRow {
                            cells: vec![TableCell {
                                paragraphs: vec![paragraph(text)],
                            }],
                        },
                    ],
                    ..SimpleTable::default()
                })],
                ..DocumentSection::default()
            }],
            ..Document::default()
        };
        let written = write_markdown(&document).unwrap();
        let reread = read_markdown(&written.markdown).unwrap();
        let DocumentBlock::Table(table) = &reread.document.sections[0].blocks[0] else {
            panic!("table expected in {:?}", written.markdown)
        };
        for row in &table.rows {
            let cell: String = row.cells[0].paragraphs.iter().map(paragraph_text).collect();
            assert_eq!(cell, text, "{:?}", written.markdown);
        }
    }
}

#[test]
fn styled_boundary_spaces_in_headings_and_cells_survive_markdown() {
    for (bold, italic, code) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        for runs in [
            vec![styled(" x ", bold, italic, code)],
            vec![
                plain_run(" "),
                styled("x", bold, italic, code),
                plain_run(" "),
            ],
            vec![styled(" x", bold, italic, code), plain_run(" y ")],
        ] {
            let expected: String = runs.iter().map(|run| run.text.as_str()).collect();
            let heading = heading_document(runs.clone());
            let written = write_markdown(&heading).unwrap();
            let reread = read_markdown(&written.markdown).unwrap();
            let DocumentBlock::Paragraph(p) = &reread.document.sections[0].blocks[0] else {
                panic!("heading expected")
            };
            assert_eq!(paragraph_text(p), expected, "{:?}", written.markdown);

            let written = write_markdown(&table_document(runs)).unwrap();
            let reread = read_markdown(&written.markdown).unwrap();
            let DocumentBlock::Table(table) = &reread.document.sections[0].blocks[0] else {
                panic!("table expected")
            };
            let cell: String = table.rows[0].cells[0]
                .paragraphs
                .iter()
                .map(paragraph_text)
                .collect();
            assert_eq!(cell, expected, "{:?}", written.markdown);
        }
    }
}
