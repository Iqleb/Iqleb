use super::*;
use crate::rich_content::{
    CanvasRect, CanvasSize, PageElement, Paragraph, Run, TableRow, TextStyle,
};

fn cell(text: &str, direction: TextDirection) -> TableCell {
    let mut paragraph = Paragraph {
        runs: vec![Run {
            text: text.into(),
            style: TextStyle::default(),
            link: None,
            image: None,
        }],
        ..Paragraph::default()
    };
    paragraph.style.direction = direction;
    TableCell {
        paragraphs: vec![paragraph],
    }
}

fn table(rows: &[&[(&str, TextDirection)]]) -> SimpleTable {
    SimpleTable {
        rows: rows
            .iter()
            .map(|row| TableRow {
                cells: row
                    .iter()
                    .map(|(text, direction)| cell(text, *direction))
                    .collect(),
            })
            .collect(),
        ..SimpleTable::default()
    }
}

fn page(table: SimpleTable) -> DocumentPage {
    DocumentPage {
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
            content: PageElementContent::Table(table),
        }]),
    }
}

fn written_and_previewed(table: SimpleTable) -> (PdfTable, PdfTablePreview) {
    let page = page(table.clone());
    let written = page_table(&page, 1, &table, false).unwrap();
    let previewed = preview_tables(&Document {
        pages: vec![page],
        ..Document::default()
    })
    .remove(0);
    (written, previewed)
}

const RTL: TextDirection = TextDirection::RightToLeft;
const LTR: TextDirection = TextDirection::LeftToRight;

#[test]
fn a_table_with_half_its_lettered_cells_right_to_left_keeps_the_page_order() {
    let (written, previewed) = written_and_previewed(table(&[&[("ب", RTL), ("a", LTR)]]));

    assert_eq!(written.direction, LTR);
    assert_eq!(written.rows, [["ب", "a"]]);
    assert_eq!(previewed.first_rows, written.rows);
}

#[test]
fn a_right_to_left_table_read_in_page_order_is_reversed_for_the_sheet_and_the_preview() {
    let (written, previewed) =
        written_and_previewed(table(&[&[("ج", RTL), ("ب", RTL), ("1", LTR)]]));

    assert_eq!(written.direction, RTL);
    assert_eq!(written.rows, [["1", "ب", "ج"]]);
    assert_eq!(previewed.first_rows, written.rows);
}

#[test]
fn a_right_to_left_table_already_in_logical_order_is_not_reversed_again() {
    let mut logical = table(&[&[("ب", RTL), ("ج", RTL)]]);
    logical.direction = RTL;
    let (written, previewed) = written_and_previewed(logical);

    assert_eq!(written.direction, RTL);
    assert_eq!(written.rows, [["ب", "ج"]]);
    assert_eq!(previewed.first_rows, written.rows);
}

#[test]
fn the_preview_counts_the_columns_of_the_widest_row() {
    let (_, previewed) = written_and_previewed(table(&[
        &[("a", LTR)],
        &[("b", LTR), ("c", LTR), ("d", LTR)],
        &[("e", LTR), ("f", LTR)],
    ]));

    assert_eq!(previewed.columns, 3);
    assert_eq!(previewed.rows, 3);
}
