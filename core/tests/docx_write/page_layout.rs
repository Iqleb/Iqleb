use super::support::*;
use iqleb_core::rich_content::{
    read_markdown, CanvasSize, Document, DocumentBlock, DocumentSection, EmbeddedMedia, Image,
    MediaId,
};
use std::collections::BTreeMap;

#[test]
fn markdown_tables_separated_by_a_blank_line_stay_separate_tables() {
    let markdown = "| Item | Qty |\n|------|-----|\n| Tea | 3 |\n\n| Name | Price | Note |\n|------|-------|------|\n| Cake | 5 | new |\n\n| A |\n|---|\n| 1 |\n";
    let document = read_markdown(markdown).expect("read markdown").document;
    let xml = package_part_of(&document, "adjacent-tables.docx", "word/document.xml");
    assert_eq!(xml.matches("<w:tbl>").count(), 3);
    assert!(!xml.contains("</w:tbl><w:tbl>"));
    assert_eq!(xml.matches("</w:tbl><w:p/><w:tbl>").count(), 2);
    assert!(xml.contains("</w:tbl><w:sectPr>"));
}

#[test]
fn separated_tables_get_no_extra_paragraph() {
    let markdown = "| A |\n|---|\n| 1 |\n\ntext\n\n| B |\n|---|\n| 2 |\n";
    let document = read_markdown(markdown).expect("read markdown").document;
    let xml = package_part_of(&document, "separated-tables.docx", "word/document.xml");
    assert!(!xml.contains("<w:p/>"));
}

const TEXT_WIDTH_TWIPS: i64 = 9360;

const TEXT_WIDTH_EMU: i64 = TEXT_WIDTH_TWIPS * 635;

fn markdown_table(columns: usize) -> String {
    let row = |label: &str| {
        let cells: Vec<String> = (0..columns)
            .map(|column| format!("{label}c{column}"))
            .collect();
        format!("| {} |\n", cells.join(" | "))
    };
    format!("{}|{}\n{}", row("h"), "---|".repeat(columns), row("r"))
}

fn image_document(width_emu: i64, height_emu: i64) -> Document {
    let media = MediaId("picture".into());
    Document {
        media: BTreeMap::from([(
            media.clone(),
            EmbeddedMedia {
                media_type: "image/png".into(),
                bytes: IMAGE_BYTES.to_vec(),
            },
        )]),
        sections: vec![DocumentSection {
            blocks: vec![DocumentBlock::Image(Image {
                media,
                alt_text: None,
                description: None,
                size: Some(CanvasSize {
                    width_emu,
                    height_emu,
                }),
                flip_horizontal: false,
                flip_vertical: false,
                rotation_degrees: 0,
            })],
            ..DocumentSection::default()
        }],
        ..Document::default()
    }
}

#[test]
fn markdown_tables_of_any_width_fill_exactly_the_text_width() {
    for columns in [1usize, 2, 5, 6, 8, 20, 60, 4096] {
        let document = read_markdown(&markdown_table(columns))
            .expect("read markdown")
            .document;
        let xml = package_part_of(&document, "wide-table.docx", "word/document.xml");
        let grid = attribute_values(&xml, "w:gridCol", "w:w");
        assert_eq!(grid.len(), columns);
        assert_eq!(
            grid.iter().sum::<i64>(),
            TEXT_WIDTH_TWIPS.max(columns as i64)
        );
        assert!(grid.iter().all(|width| *width > 0));
        let cells = attribute_values(&xml, "w:tcW", "w:w");
        assert_eq!(cells.len(), 2 * columns);
        assert_eq!(cells[..columns], grid[..]);
        assert_eq!(cells[columns..], grid[..]);
        assert_eq!(attribute_values(&xml, "w:tblW", "w:w"), [TEXT_WIDTH_TWIPS]);
        assert!(xml.contains("<w:tblLayout w:type=\"fixed\"/>"));
    }
}

#[test]
fn every_section_defines_the_letter_page_with_one_inch_margins() {
    let document = read_markdown("one\n\ntwo\n")
        .expect("read markdown")
        .document;
    let xml = package_part_of(&document, "page.docx", "word/document.xml");
    assert_eq!(attribute_values(&xml, "w:pgSz", "w:w"), [12240]);
    assert_eq!(attribute_values(&xml, "w:pgSz", "w:h"), [15840]);
    for side in ["w:top", "w:right", "w:bottom", "w:left"] {
        assert_eq!(attribute_values(&xml, "w:pgMar", side), [1440]);
    }
}

#[test]
fn pictures_wider_than_the_text_width_scale_down_keeping_their_aspect_ratio() {
    for (width, height, expected_width, expected_height) in [
        (11_430_000, 1_270_000, TEXT_WIDTH_EMU, 660_400),
        (914_400, 457_200, 914_400, 457_200),
        (TEXT_WIDTH_EMU, 12_345, TEXT_WIDTH_EMU, 12_345),
        (
            4_000_000_000_000_000_000,
            2_000_000_000_000_000_000,
            TEXT_WIDTH_EMU,
            2_971_800,
        ),
        (4_000_000_000_000_000_000, 1, TEXT_WIDTH_EMU, 1),
    ] {
        let xml = package_part_of(
            &image_document(width, height),
            "picture.docx",
            "word/document.xml",
        );
        for element in ["wp:extent", "a:ext"] {
            assert_eq!(attribute_values(&xml, element, "cx"), [expected_width]);
            assert_eq!(attribute_values(&xml, element, "cy"), [expected_height]);
        }
    }
}

#[test]
fn pictures_taller_than_the_text_height_scale_down_keeping_their_aspect_ratio() {
    const TEXT_HEIGHT_EMU: i64 = 12_960 * 635;
    for (width, height, expected_width, expected_height) in [
        (1_905_000, 22_860_000, 685_800, TEXT_HEIGHT_EMU),
        (914_400, TEXT_HEIGHT_EMU, 914_400, TEXT_HEIGHT_EMU),
        (
            TEXT_WIDTH_EMU * 2,
            TEXT_HEIGHT_EMU * 4,
            TEXT_WIDTH_EMU / 2,
            TEXT_HEIGHT_EMU,
        ),
        (
            TEXT_WIDTH_EMU * 4,
            TEXT_HEIGHT_EMU * 2,
            TEXT_WIDTH_EMU,
            TEXT_HEIGHT_EMU / 2,
        ),
        (1, 4_000_000_000_000_000_000, 1, TEXT_HEIGHT_EMU),
    ] {
        let xml = package_part_of(
            &image_document(width, height),
            "tall.docx",
            "word/document.xml",
        );
        for element in ["wp:extent", "a:ext"] {
            assert_eq!(attribute_values(&xml, element, "cx"), [expected_width]);
            assert_eq!(attribute_values(&xml, element, "cy"), [expected_height]);
        }
    }
}
