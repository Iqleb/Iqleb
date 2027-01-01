use iqleb_core::rich_content::{
    CellBorders, CellSpan, ObjectContent, ObjectDetail, ObjectFrame, Paragraph, RgbColor,
    ShapeStroke, SimpleTable, SlideElement, SlideObject, TableCell, TableDetail, TableRow,
};
use iqleb_core::slide_render::{Op, Segment};

use super::support::*;

fn side(red: u8, width_points: f32) -> Option<ShapeStroke> {
    Some(ShapeStroke {
        color: Some(RgbColor {
            red,
            green: 0,
            blue: 0,
        }),
        width_emu: Some(emu(width_points)),
    })
}

fn table(borders: Vec<Vec<CellBorders>>, spans: Vec<CellSpan>) -> SlideElement {
    let rows = (0..2)
        .map(|row| TableRow {
            cells: (0..3)
                .map(|column| TableCell {
                    paragraphs: vec![Paragraph {
                        runs: vec![run(&format!("r{row}c{column}"))],
                        ..Paragraph::default()
                    }],
                })
                .collect(),
        })
        .collect();
    SlideElement::Object(Box::new(SlideObject {
        id: None,
        name: None,
        frame: ObjectFrame {
            bounds: Some(bounds(0.0, 0.0, 300.0, 100.0)),
            ..ObjectFrame::default()
        },
        content: ObjectContent::Table(SimpleTable {
            rows,
            ..SimpleTable::default()
        }),
        detail: ObjectDetail {
            table: Some(TableDetail {
                column_widths_emu: vec![emu(100.0); 3],
                row_heights_emu: vec![emu(50.0); 2],
                cell_fills: vec![vec![None; 3]; 2],
                cell_borders: borders,
                spans,
                ..TableDetail::default()
            }),
            ..ObjectDetail::default()
        },
    }))
}

type Line = (u8, f32, (f32, f32), (f32, f32));

fn lines(element: SlideElement) -> Vec<Line> {
    scene(&one_slide(vec![element])).pages[0]
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Path(path) if path.fill.is_none() => {
                let stroke = path.stroke?;
                match path.segments[..] {
                    [Segment::Move(x0, y0), Segment::Line(x1, y1)] => {
                        Some((stroke.color.red, stroke.width, (x0, y0), (x1, y1)))
                    }
                    _ => None,
                }
            }
            _ => None,
        })
        .collect()
}

fn borders(each: impl Fn(usize, usize) -> CellBorders) -> Vec<Vec<CellBorders>> {
    (0..2)
        .map(|row| (0..3).map(|column| each(row, column)).collect())
        .collect()
}

#[test]
fn each_side_is_one_line_with_its_own_colour_and_width() {
    let drawn = lines(table(
        borders(|row, column| {
            if (row, column) == (1, 2) {
                CellBorders {
                    top: side(10, 1.0),
                    right: side(20, 2.0),
                    bottom: side(30, 3.0),
                    left: side(40, 4.0),
                }
            } else {
                CellBorders::default()
            }
        }),
        Vec::new(),
    ));
    assert_eq!(
        drawn,
        [
            (10, 1.0, (200.0, 50.0), (300.0, 50.0)),
            (20, 2.0, (300.0, 50.0), (300.0, 100.0)),
            (30, 3.0, (200.0, 100.0), (300.0, 100.0)),
            (40, 4.0, (200.0, 50.0), (200.0, 100.0)),
        ]
    );
}

#[test]
fn a_table_without_border_rows_keeps_one_outlined_rectangle_per_cell() {
    assert!(lines(table(Vec::new(), Vec::new())).is_empty());
    let outlined = scene(&one_slide(vec![table(Vec::new(), Vec::new())])).pages[0]
        .ops
        .iter()
        .filter(|op| matches!(op, Op::Path(path) if path.stroke.is_some()))
        .count();
    assert_eq!(outlined, 6);
}

#[test]
fn a_zero_width_side_is_not_drawn() {
    let drawn = lines(table(
        borders(|row, column| CellBorders {
            top: if (row, column) == (0, 0) {
                side(1, 0.0)
            } else {
                None
            },
            ..CellBorders::default()
        }),
        Vec::new(),
    ));
    assert!(drawn.is_empty());
}

#[test]
fn a_merged_cell_takes_its_right_side_from_its_last_column_and_bottom_from_its_last_row() {
    let drawn = lines(table(
        borders(|row, column| match (row, column) {
            (0, 0) => CellBorders {
                right: side(1, 1.0),
                bottom: side(2, 1.0),
                ..CellBorders::default()
            },
            (0, 1) => CellBorders {
                right: side(3, 1.0),
                ..CellBorders::default()
            },
            _ => CellBorders::default(),
        }),
        vec![CellSpan {
            row: 0,
            column: 0,
            rows: 1,
            columns: 2,
        }],
    ));
    assert_eq!(
        drawn,
        [
            (3, 1.0, (200.0, 0.0), (200.0, 50.0)),
            (2, 1.0, (0.0, 50.0), (200.0, 50.0)),
        ]
    );
}
