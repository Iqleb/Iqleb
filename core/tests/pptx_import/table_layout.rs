use iqleb_core::rich_content::RgbColor;
use iqleb_core::slide_render::{Op, PathOp};

use super::support::{box_of, deck_with_slide, ops_of, read_parts, table_xml, with_table_styles};

const FRAME: (f32, f32, f32, f32) = (50.0, 50.0, 400.0, 130.0);
const PLAIN: &str = "";
const NO_PROPERTIES: &str = ">";

fn cells(properties: &str, grid: &[i64], rows: &[(i64, &[&str])]) -> Vec<PathOp> {
    let deck = deck_with_slide("", &table_xml(10, FRAME, properties, grid, rows));
    ops_of(&read_parts(&deck))
        .into_iter()
        .filter_map(|op| match op {
            Op::Path(path) => Some(path),
            _ => None,
        })
        .collect()
}

#[test]
fn grid_columns_set_the_column_widths() {
    let paths = cells(
        NO_PROPERTIES,
        &[1_270_000, 3_810_000],
        &[(1_270_000, &[PLAIN, PLAIN])],
    );
    let widths: Vec<f32> = paths.iter().map(|path| box_of(path).2).collect();
    assert!((widths[0] - 100.0).abs() < 0.01, "{widths:?}");
    assert!((widths[1] - 300.0).abs() < 0.01, "{widths:?}");
}

#[test]
fn row_heights_set_the_minimum_row_heights() {
    let paths = cells(
        NO_PROPERTIES,
        &[2_540_000, 2_540_000],
        &[(1_270_000, &[PLAIN, PLAIN]), (381_000, &[PLAIN, PLAIN])],
    );
    let heights: Vec<f32> = paths.iter().map(|path| box_of(path).3).collect();
    assert!((heights[0] - 100.0).abs() < 0.01, "{heights:?}");
    assert!(heights[2] < 60.0, "{heights:?}");
}

#[test]
fn a_cell_fill_paints_the_cell() {
    let red = RgbColor {
        red: 255,
        green: 0,
        blue: 0,
    };
    let paths = cells(
        NO_PROPERTIES,
        &[2_540_000, 2_540_000],
        &[(
            1_270_000,
            &[
                r#"<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill>"#,
                PLAIN,
            ],
        )],
    );
    assert_eq!(paths[0].fill, Some(red));
    assert_eq!(paths[1].fill, None);
}

#[test]
fn a_table_style_fills_the_header_row_and_bands() {
    let styles = r#"<?xml version="1.0" encoding="UTF-8"?><a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{AAAA}"><a:tblStyle styleId="{AAAA}" styleName="Test"><a:wholeTbl><a:tcStyle><a:fill><a:solidFill><a:srgbClr val="EEEEEE"/></a:solidFill></a:fill></a:tcStyle></a:wholeTbl><a:band1H><a:tcStyle><a:fill><a:solidFill><a:srgbClr val="CCCCCC"/></a:solidFill></a:fill></a:tcStyle></a:band1H><a:firstRow><a:tcStyle><a:fill><a:solidFill><a:srgbClr val="112233"/></a:solidFill></a:fill></a:tcStyle></a:firstRow></a:tblStyle></a:tblStyleLst>"#;
    let mut deck = deck_with_slide(
        "",
        &table_xml(
            10,
            FRAME,
            r#"firstRow="1" bandRow="1"><a:tableStyleId>{AAAA}</a:tableStyleId>"#,
            &[2_540_000],
            &[
                (380_000, &[PLAIN]),
                (380_000, &[PLAIN]),
                (380_000, &[PLAIN]),
            ],
        ),
    );
    deck = with_table_styles(deck, styles);
    let paths: Vec<PathOp> = ops_of(&read_parts(&deck))
        .into_iter()
        .filter_map(|op| match op {
            Op::Path(path) => Some(path),
            _ => None,
        })
        .collect();
    let fills: Vec<Option<(u8, u8, u8)>> = paths
        .iter()
        .map(|path| path.fill.map(|c| (c.red, c.green, c.blue)))
        .collect();
    assert_eq!(
        fills,
        [
            Some((0x11, 0x22, 0x33)),
            Some((0xCC, 0xCC, 0xCC)),
            Some((0xEE, 0xEE, 0xEE))
        ]
    );
}
