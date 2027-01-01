use iqleb_core::rich_content::{
    CanvasRect, CellBorders, ModelValidationError, ObjectContent, ObjectDetail, ObjectFrame,
    Paragraph, Presentation, RgbColor, Run, ShapeStroke, SimpleTable, Slide, SlideElement,
    SlideObject, TableCell, TableDetail, TableRow, TextStyle, MAX_TABLE_BORDER_EMU,
};

use super::support::{parts, read, written};

fn stroke(red: u8, width: i64) -> Option<ShapeStroke> {
    Some(ShapeStroke {
        color: Some(RgbColor {
            red,
            green: 1,
            blue: 2,
        }),
        width_emu: Some(width),
    })
}

fn cell(text: &str, bold: bool, red: u8) -> TableCell {
    TableCell {
        paragraphs: vec![Paragraph {
            runs: vec![Run {
                text: text.to_owned(),
                style: TextStyle {
                    bold,
                    color: Some(RgbColor {
                        red,
                        green: 0,
                        blue: 0,
                    }),
                    ..TextStyle::default()
                },
                link: None,
                image: None,
            }],
            ..Paragraph::default()
        }],
    }
}

fn deck(borders: Vec<Vec<CellBorders>>) -> Presentation {
    let rows = vec![
        TableRow {
            cells: vec![cell("a", true, 9), cell("b", false, 8)],
        },
        TableRow {
            cells: vec![cell("c", false, 7), cell("d", false, 6)],
        },
    ];
    Presentation {
        slides: vec![Slide {
            elements: vec![SlideElement::Object(Box::new(SlideObject {
                id: None,
                name: None,
                frame: ObjectFrame {
                    bounds: Some(CanvasRect {
                        x_emu: 0,
                        y_emu: 0,
                        width_emu: 2_000_000,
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
                        column_widths_emu: vec![1_000_000; 2],
                        row_heights_emu: vec![500_000; 2],
                        cell_fills: vec![vec![None; 2]; 2],
                        cell_borders: borders,
                        ..TableDetail::default()
                    }),
                    ..ObjectDetail::default()
                },
            }))],
            ..Slide::default()
        }],
        ..Presentation::default()
    }
}

fn borders() -> Vec<Vec<CellBorders>> {
    let cell = |top, right, bottom, left| CellBorders {
        top,
        right,
        bottom,
        left,
    };
    vec![
        vec![
            cell(
                stroke(10, 12_700),
                stroke(11, 25_400),
                stroke(12, 38_100),
                None,
            ),
            cell(
                stroke(10, 12_700),
                None,
                stroke(12, 38_100),
                stroke(11, 25_400),
            ),
        ],
        vec![
            cell(stroke(12, 38_100), stroke(11, 25_400), None, None),
            cell(stroke(12, 38_100), None, None, stroke(11, 25_400)),
        ],
    ]
}

#[test]
fn style_borders_and_text_colours_survive_write_then_read() {
    let original = deck(borders());
    let (_directory, path, _bytes) = written(&original);
    let read = read(&path);
    let table = |presentation: &Presentation| match &presentation.slides[0].elements[0] {
        SlideElement::Object(object) => (
            object.content.clone(),
            object.detail.table.clone().expect("detail"),
        ),
        _ => panic!("object"),
    };
    let (before, before_detail) = table(&original);
    let (after, after_detail) = table(&read);
    assert_eq!(before_detail.cell_borders, after_detail.cell_borders);
    assert_eq!(before, after);
}

#[test]
fn the_writer_emits_one_line_element_per_side() {
    let (_directory, _path, bytes) = written(&deck(borders()));
    let part = parts(&bytes)
        .into_iter()
        .find(|(name, _)| name == "ppt/slides/slide1.xml")
        .expect("slide part");
    let xml = String::from_utf8(part.1).expect("utf8");
    assert_eq!(xml.matches("<a:lnB ").count(), 4, "{xml}");
    assert!(xml.contains(r#"<a:lnL w="0"><a:noFill/></a:lnL>"#));
    assert!(xml.contains(r#"<a:lnR w="25400">"#));
}

#[test]
fn a_border_table_that_does_not_fit_the_grid_or_the_range_is_invalid() {
    let mut short = borders();
    short.pop();
    assert_eq!(
        deck(short).validate(),
        Err(ModelValidationError::TableLayoutInvalid { slide: 0 })
    );
    let mut wide = borders();
    wide[0][0].top = stroke(1, MAX_TABLE_BORDER_EMU + 1);
    assert_eq!(
        deck(wide).validate(),
        Err(ModelValidationError::TableLayoutInvalid { slide: 0 })
    );
    let mut negative = borders();
    negative[1][1].left = stroke(1, -1);
    assert_eq!(
        deck(negative).validate(),
        Err(ModelValidationError::TableLayoutInvalid { slide: 0 })
    );
    assert!(deck(borders()).validate().is_ok());
    assert!(deck(Vec::new()).validate().is_ok());
}
