use iqleb_core::rich_content::{
    read_pptx, write_pptx, CanvasRect, CellSpan, ObjectContent, ObjectDetail, ObjectFrame,
    Presentation, SimpleTable, Slide, SlideElement, SlideObject, TableCell, TableDetail, TableRow,
};

use super::support::{parts, written};

fn deck(spans: Vec<CellSpan>) -> Presentation {
    let rows = (0..2)
        .map(|_| TableRow {
            cells: vec![TableCell::default(); 3],
        })
        .collect();
    Presentation {
        slides: vec![Slide {
            elements: vec![SlideElement::Object(Box::new(SlideObject {
                id: Some(2),
                name: Some("Table".to_owned()),
                frame: ObjectFrame {
                    bounds: Some(CanvasRect {
                        x_emu: 0,
                        y_emu: 0,
                        width_emu: 3_000_000,
                        height_emu: 1_000_000,
                    }),
                    ..ObjectFrame::default()
                },
                content: ObjectContent::Table(SimpleTable {
                    rows,
                    ..SimpleTable::default()
                }),
                detail: ObjectDetail {
                    table: Some(TableDetail {
                        column_widths_emu: vec![1_000_000; 3],
                        row_heights_emu: vec![500_000; 2],
                        cell_fills: vec![vec![None; 3]; 2],
                        cell_gradients: Vec::new(),
                        cell_borders: Vec::new(),
                        spans,
                    }),
                    ..ObjectDetail::default()
                },
            }))],
            ..Slide::default()
        }],
        ..Presentation::default()
    }
}

fn slide_xml(presentation: &Presentation) -> String {
    let (_directory, _path, bytes) = written(presentation);
    let part = parts(&bytes)
        .into_iter()
        .find(|(name, _)| name == "ppt/slides/slide1.xml")
        .expect("slide part");
    String::from_utf8(part.1).expect("utf8")
}

#[test]
fn spans_are_written_as_grid_span_row_span_and_merge_flags() {
    let xml = slide_xml(&deck(vec![CellSpan {
        row: 0,
        column: 0,
        rows: 2,
        columns: 2,
    }]));
    assert_eq!(
        xml.matches("<a:tc gridSpan=\"2\" rowSpan=\"2\">").count(),
        1
    );
    assert_eq!(xml.matches("<a:tc hMerge=\"1\">").count(), 1);
    assert_eq!(xml.matches("<a:tc vMerge=\"1\">").count(), 1);
    assert_eq!(xml.matches("<a:tc hMerge=\"1\" vMerge=\"1\">").count(), 1);
    assert_eq!(xml.matches("<a:tc>").count(), 2);
}

#[test]
fn a_table_without_spans_writes_plain_cells_and_reads_back() {
    let presentation = deck(Vec::new());
    let xml = slide_xml(&presentation);
    assert_eq!(xml.matches("<a:tc>").count(), 6);
    assert!(!xml.contains("gridSpan"));
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("deck.pptx");
    write_pptx(&presentation, &path).unwrap();
    read_pptx(&path).unwrap();
}
