use iqleb_core::rich_content::{
    CellSpan, ObjectContent, ObjectDetail, ObjectFrame, Paragraph, SimpleTable, SlideElement,
    SlideObject, TableCell, TableDetail, TableRow,
};
use iqleb_core::slide_render::{Op, PathOp, Segment};

use super::support::*;

fn cell(text: &str) -> TableCell {
    TableCell {
        paragraphs: vec![Paragraph {
            runs: vec![run(text)],
            ..Paragraph::default()
        }],
    }
}

fn table(spans: Vec<CellSpan>) -> SlideElement {
    let rows = (0..3)
        .map(|row| TableRow {
            cells: (0..3)
                .map(|column| cell(&format!("r{row}c{column}")))
                .collect(),
        })
        .collect();
    SlideElement::Object(Box::new(SlideObject {
        id: None,
        name: None,
        frame: ObjectFrame {
            bounds: Some(bounds(0.0, 0.0, 300.0, 150.0)),
            ..ObjectFrame::default()
        },
        content: ObjectContent::Table(SimpleTable {
            rows,
            ..SimpleTable::default()
        }),
        detail: ObjectDetail {
            table: Some(TableDetail {
                column_widths_emu: vec![emu(100.0); 3],
                row_heights_emu: vec![emu(50.0); 3],
                cell_fills: vec![vec![None; 3]; 3],
                cell_gradients: Vec::new(),
                cell_borders: Vec::new(),
                spans,
            }),
            ..ObjectDetail::default()
        },
    }))
}

fn extent(path: &PathOp) -> (f32, f32) {
    let points: Vec<(f32, f32)> = path
        .segments
        .iter()
        .filter_map(|segment| match *segment {
            Segment::Move(x, y) | Segment::Line(x, y) => Some((x, y)),
            _ => None,
        })
        .collect();
    let spread = |value: fn(&(f32, f32)) -> f32| {
        let max = points.iter().map(value).fold(f32::MIN, f32::max);
        let min = points.iter().map(value).fold(f32::MAX, f32::min);
        max - min
    };
    (spread(|point| point.0), spread(|point| point.1))
}

fn cell_extents(spans: Vec<CellSpan>) -> Vec<(f32, f32)> {
    let presentation = one_slide(vec![table(spans)]);
    scene(&presentation).pages[0]
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Path(path) => Some(extent(path)),
            _ => None,
        })
        .collect()
}

#[test]
fn an_unmerged_table_draws_one_rectangle_per_cell() {
    assert_eq!(cell_extents(Vec::new()).len(), 9);
}

#[test]
fn a_column_span_draws_one_wide_cell_in_place_of_its_covered_cells() {
    let extents = cell_extents(vec![CellSpan {
        row: 0,
        column: 0,
        rows: 1,
        columns: 2,
    }]);
    assert_eq!(extents.len(), 8);
    assert!(extents
        .iter()
        .any(|(width, _)| (*width - 200.0).abs() < 0.01));
}

#[test]
fn a_row_span_draws_one_tall_cell_and_keeps_its_text() {
    let spans = vec![CellSpan {
        row: 0,
        column: 2,
        rows: 3,
        columns: 1,
    }];
    let extents = cell_extents(spans.clone());
    assert_eq!(extents.len(), 7);
    assert!(extents
        .iter()
        .any(|(_, height)| (*height - 150.0).abs() < 0.01));
    let presentation = one_slide(vec![table(spans)]);
    let scene = scene(&presentation);
    let text = drawn_text(&scene, 0);
    assert!(text.contains("r0c2"));
    assert!(!text.contains("r1c2"));
}

#[test]
fn a_block_span_covers_both_directions() {
    let extents = cell_extents(vec![CellSpan {
        row: 1,
        column: 1,
        rows: 2,
        columns: 2,
    }]);
    assert_eq!(extents.len(), 6);
    assert!(extents
        .iter()
        .any(|(width, height)| (*width - 200.0).abs() < 0.01 && (*height - 100.0).abs() < 0.01));
}
