use iqleb_core::rich_content::{
    ObjectContent, Presentation, RgbColor, ShapeStroke, SimpleTable, SlideElement, TableDetail,
    MAX_TABLE_BORDER_EMU,
};
use iqleb_core::slide_render::{Op, PathOp};

use super::support::{deck_with_slide, ops_of, read_parts, table_xml, with_table_styles};

const FRAME: (f32, f32, f32, f32) = (50.0, 50.0, 400.0, 130.0);
const NAMESPACE: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PLAIN: &str = "";

fn styles(parts: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><a:tblStyleLst xmlns:a="{NAMESPACE}" def="{{AAAA}}"><a:tblStyle styleId="{{AAAA}}" styleName="Test">{parts}</a:tblStyle></a:tblStyleLst>"#
    )
}

fn line(hex: &str, width: i64) -> String {
    format!(r#"<a:ln w="{width}"><a:solidFill><a:srgbClr val="{hex}"/></a:solidFill></a:ln>"#)
}

fn fill(hex: &str) -> String {
    format!(r#"<a:fill><a:solidFill><a:srgbClr val="{hex}"/></a:solidFill></a:fill>"#)
}

fn deck(style: &str, flags: &str, columns: usize, rows: usize, cell: &str) -> Presentation {
    let grid = vec![1_270_000; columns];
    let row = (380_000, vec![cell; columns]);
    let rows: Vec<(i64, &[&str])> = (0..rows).map(|_| (row.0, row.1.as_slice())).collect();
    let properties = format!(r#"{flags}><a:tableStyleId>{{AAAA}}</a:tableStyleId>"#);
    let parts = with_table_styles(
        deck_with_slide("", &table_xml(10, FRAME, &properties, &grid, &rows)),
        style,
    );
    read_parts(&parts)
}

fn table_of(deck: &Presentation) -> (&SimpleTable, &TableDetail) {
    deck.slides[0]
        .elements
        .iter()
        .find_map(|element| match element {
            SlideElement::Object(object) => match (&object.content, &object.detail.table) {
                (ObjectContent::Table(table), Some(detail)) => Some((table, detail)),
                _ => None,
            },
            _ => None,
        })
        .expect("a table")
}

fn hex(color: Option<RgbColor>) -> String {
    color.map_or_else(
        || "none".to_owned(),
        |color| format!("{:02X}{:02X}{:02X}", color.red, color.green, color.blue),
    )
}

fn stroke(stroke: Option<ShapeStroke>) -> (String, Option<i64>) {
    stroke.map_or(("none".to_owned(), None), |stroke| {
        (hex(stroke.color), stroke.width_emu)
    })
}

fn fills_of(deck: &Presentation) -> Vec<Vec<String>> {
    table_of(deck)
        .1
        .cell_fills
        .iter()
        .map(|row| row.iter().map(|color| hex(*color)).collect())
        .collect()
}

fn paths(deck: &Presentation) -> Vec<PathOp> {
    ops_of(deck)
        .into_iter()
        .filter_map(|op| match op {
            Op::Path(path) => Some(path),
            _ => None,
        })
        .collect()
}

#[test]
fn a_custom_style_gives_first_row_bands_first_column_borders_and_text_colours() {
    let style = styles(&format!(
        r#"<a:wholeTbl><a:tcTxStyle><a:srgbClr val="222222"/></a:tcTxStyle><a:tcStyle><a:tcBdr><a:insideH>{}</a:insideH><a:insideV><a:ln><a:noFill/></a:ln></a:insideV></a:tcBdr>{}</a:tcStyle></a:wholeTbl><a:band1H><a:tcStyle>{}</a:tcStyle></a:band1H><a:firstCol><a:tcTxStyle i="on"><a:srgbClr val="0000FF"/></a:tcTxStyle></a:firstCol><a:firstRow><a:tcTxStyle b="on"><a:srgbClr val="FFFFFF"/></a:tcTxStyle><a:tcStyle><a:tcBdr><a:bottom>{}</a:bottom></a:tcBdr>{}</a:tcStyle></a:firstRow>"#,
        line("00FF00", 12_700),
        fill("EEEEEE"),
        fill("CCCCCC"),
        line("FF0000", 38_100),
        fill("112233"),
    ));
    let presentation = deck(
        &style,
        r#"firstRow="1" firstCol="1" bandRow="1""#,
        2,
        3,
        PLAIN,
    );
    let (table, detail) = table_of(&presentation);
    let run =
        |row: usize, column: usize| &table.rows[row].cells[column].paragraphs[0].runs[0].style;
    assert_eq!(
        fills_of(&presentation),
        [
            ["112233", "112233"],
            ["CCCCCC", "CCCCCC"],
            ["EEEEEE", "EEEEEE"]
        ]
    );
    assert!(run(0, 0).bold && run(0, 0).italic);
    assert_eq!(hex(run(0, 0).color), "FFFFFF");
    assert!(run(0, 1).bold && !run(0, 1).italic);
    assert!(!run(1, 0).bold && run(1, 0).italic);
    assert_eq!(hex(run(1, 0).color), "0000FF");
    assert_eq!(hex(run(1, 1).color), "222222");
    let red = ("FF0000".to_owned(), Some(38_100));
    let green = ("00FF00".to_owned(), Some(12_700));
    let none = ("none".to_owned(), None);
    assert_eq!(stroke(detail.cell_borders[0][0].bottom), red);
    assert_eq!(stroke(detail.cell_borders[1][0].top), red);
    assert_eq!(stroke(detail.cell_borders[0][0].top), none);
    assert_eq!(stroke(detail.cell_borders[0][0].right), none);
    assert_eq!(stroke(detail.cell_borders[1][1].bottom), green);
    assert_eq!(stroke(detail.cell_borders[2][1].top), green);
    assert_eq!(stroke(detail.cell_borders[2][1].bottom), none);
    assert!(presentation.validate().is_ok());
}

#[test]
fn the_renderer_draws_style_borders_as_lines_and_style_text_colours() {
    let style = styles(&format!(
        r#"<a:wholeTbl><a:tcTxStyle><a:srgbClr val="0000FF"/></a:tcTxStyle><a:tcStyle><a:tcBdr><a:insideH>{}</a:insideH></a:tcBdr></a:tcStyle></a:wholeTbl>"#,
        line("FF0000", 25_400)
    ));
    let presentation = deck(&style, r#"bandRow="0""#, 1, 2, PLAIN);
    let lines: Vec<PathOp> = paths(&presentation)
        .into_iter()
        .filter(|path| path.stroke.is_some())
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let stroke = lines[0].stroke.expect("stroke");
    assert_eq!(hex(Some(stroke.color)), "FF0000");
    assert!((stroke.width - 2.0).abs() < 0.001, "{}", stroke.width);
    let blue = ops_of(&presentation).into_iter().any(|op| match op {
        Op::Text(text) => hex(Some(text.color)) == "0000FF",
        _ => false,
    });
    assert!(blue);
}

#[test]
fn an_explicit_cell_border_overrides_the_style() {
    let style = styles(&format!(
        r#"<a:wholeTbl><a:tcStyle><a:tcBdr><a:insideH>{}</a:insideH></a:tcBdr></a:tcStyle></a:wholeTbl>"#,
        line("FF0000", 12_700)
    ));
    let cell = r#"<a:lnB w="50800"><a:solidFill><a:srgbClr val="0000FF"/></a:solidFill></a:lnB>"#;
    let presentation = deck(&style, r#"bandRow="0""#, 1, 2, cell);
    let detail = table_of(&presentation).1;
    assert_eq!(
        stroke(detail.cell_borders[0][0].bottom),
        ("0000FF".to_owned(), Some(50_800))
    );
    assert_eq!(
        stroke(detail.cell_borders[1][0].top),
        ("0000FF".to_owned(), Some(50_800))
    );
}

#[test]
fn each_band_flag_combination_selects_its_parts() {
    let parts: String = [
        ("wholeTbl", "000001"),
        ("band1H", "000002"),
        ("band2H", "000003"),
        ("band1V", "000004"),
        ("band2V", "000005"),
        ("firstRow", "000006"),
        ("lastRow", "000007"),
        ("firstCol", "000008"),
        ("lastCol", "000009"),
    ]
    .iter()
    .map(|(part, color)| {
        format!(
            "<a:{part}><a:tcStyle>{}</a:tcStyle></a:{part}>",
            fill(color)
        )
    })
    .collect();
    let style = styles(&parts);
    let cases: [(&str, [[&str; 3]; 4]); 8] = [
        (
            r#"bandRow="0""#,
            [["000001"; 3], ["000001"; 3], ["000001"; 3], ["000001"; 3]],
        ),
        (
            r#"bandRow="1""#,
            [["000002"; 3], ["000003"; 3], ["000002"; 3], ["000003"; 3]],
        ),
        (
            r#"firstRow="1" bandRow="1""#,
            [["000006"; 3], ["000002"; 3], ["000003"; 3], ["000002"; 3]],
        ),
        (r#"bandCol="1""#, [["000004", "000005", "000004"]; 4]),
        (
            r#"firstCol="1" bandCol="1""#,
            [["000008", "000004", "000005"]; 4],
        ),
        (
            r#"firstCol="1" lastCol="1""#,
            [["000008", "000001", "000009"]; 4],
        ),
        (
            r#"firstRow="1" lastRow="1""#,
            [["000006"; 3], ["000001"; 3], ["000001"; 3], ["000007"; 3]],
        ),
        (
            r#"firstRow="1" lastRow="1" firstCol="1" lastCol="1" bandRow="1" bandCol="1""#,
            [
                ["000006"; 3],
                ["000008", "000004", "000009"],
                ["000008", "000004", "000009"],
                ["000007"; 3],
            ],
        ),
    ];
    for (flags, expected) in cases {
        let presentation = deck(&style, flags, 3, 4, PLAIN);
        let expected: Vec<Vec<String>> = expected
            .iter()
            .map(|row| row.iter().map(|color| (*color).to_owned()).collect())
            .collect();
        assert_eq!(fills_of(&presentation), expected, "{flags}");
    }
}

#[test]
fn a_style_the_deck_does_not_define_falls_back_to_the_built_in_or_to_none() {
    let properties =
        |id: &str| format!(r#"firstRow="1" bandRow="1"><a:tableStyleId>{id}</a:tableStyleId>"#);
    let medium = "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}";
    let read = |id: &str| {
        read_parts(&deck_with_slide(
            "",
            &table_xml(
                10,
                FRAME,
                &properties(id),
                &[2_540_000],
                &[(380_000, &[PLAIN]), (380_000, &[PLAIN])],
            ),
        ))
    };
    let built_in = read(medium);
    let (table, detail) = table_of(&built_in);
    let header = &table.rows[0].cells[0].paragraphs[0].runs[0].style;
    assert!(header.bold);
    assert_eq!(hex(header.color), "FFFFFF");
    assert_ne!(hex(detail.cell_fills[0][0]), "none");
    assert_eq!(
        stroke(detail.cell_borders[0][0].top),
        ("FFFFFF".to_owned(), Some(12_700))
    );
    assert_eq!(
        stroke(detail.cell_borders[0][0].bottom),
        ("FFFFFF".to_owned(), Some(38_100))
    );
    assert!(built_in.validate().is_ok());

    let unknown = read("{BBBB}");
    let (table, detail) = table_of(&unknown);
    assert!(detail.cell_borders.is_empty());
    assert_eq!(detail.cell_fills, vec![vec![None], vec![None]]);
    assert!(!table.rows[0].cells[0].paragraphs[0].runs[0].style.bold);
    assert!(paths(&unknown)
        .iter()
        .all(|path| path.stroke.is_some_and(|stroke| stroke.color
            == RgbColor {
                red: 0,
                green: 0,
                blue: 0
            })));
}

#[test]
fn a_hostile_styles_part_is_bounded_not_refused() {
    let mut many = String::new();
    for index in 0..3_000 {
        many.push_str(&format!(
            r#"<a:tblStyle styleId="{{S{index}}}" styleName="s"><a:wholeTbl><a:tcStyle>{}</a:tcStyle></a:wholeTbl></a:tblStyle>"#,
            fill("123456")
        ));
    }
    let styles_part = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><a:tblStyleLst xmlns:a="{NAMESPACE}" def="{{S0}}">{many}</a:tblStyleLst>"#
    );
    let table = |id: &str| {
        table_xml(
            10,
            FRAME,
            &format!(r#"><a:tableStyleId>{id}</a:tableStyleId>"#),
            &[2_540_000],
            &[(380_000, &[PLAIN])],
        )
    };
    let kept = read_parts(&with_table_styles(
        deck_with_slide("", &table("{S10}")),
        &styles_part,
    ));
    assert_eq!(fills_of(&kept), [["123456"]]);
    let dropped = read_parts(&with_table_styles(
        deck_with_slide("", &table("{S2999}")),
        &styles_part,
    ));
    assert_eq!(fills_of(&dropped), [["none"]]);

    let depth = 20;
    let nested = format!("{}{}", "<a:ln>".repeat(depth), "</a:ln>".repeat(depth));
    let huge = styles(&format!(
        r#"<a:wholeTbl><a:tcTxStyle b="on"><a:srgbClr val="ZZZZZZ"/></a:tcTxStyle><a:tcStyle><a:tcBdr><a:top><a:ln w="99999999999999"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></a:top><a:bottom><a:ln w="-5"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:ln></a:bottom><a:left>{nested}</a:left></a:tcBdr></a:tcStyle></a:wholeTbl>"#
    ));
    let presentation = deck(&huge, r#"bandRow="0""#, 1, 1, PLAIN);
    let detail = table_of(&presentation).1;
    let borders = detail.cell_borders[0][0];
    assert_eq!(
        borders.top.and_then(|stroke| stroke.width_emu),
        Some(MAX_TABLE_BORDER_EMU)
    );
    assert_eq!(borders.bottom.and_then(|stroke| stroke.width_emu), Some(0));
    assert!(borders.left.is_none());
    assert!(presentation.validate().is_ok());
}

#[test]
fn on_a_shared_edge_of_equal_width_the_upper_or_left_cell_wins() {
    let style = styles("<a:wholeTbl><a:tcStyle/></a:wholeTbl>");
    let properties = r#"bandRow="0"><a:tableStyleId>{AAAA}</a:tableStyleId>"#;
    let red = r#"<a:lnB w="12700"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:lnB><a:lnR w="12700"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:lnR>"#;
    let blue = r#"<a:lnT w="12700"><a:solidFill><a:srgbClr val="0000FF"/></a:solidFill></a:lnT><a:lnL w="12700"><a:solidFill><a:srgbClr val="0000FF"/></a:solidFill></a:lnL>"#;
    let presentation = read_parts(&with_table_styles(
        deck_with_slide(
            "",
            &table_xml(
                10,
                FRAME,
                properties,
                &[1_270_000, 1_270_000],
                &[(380_000, &[red, blue]), (380_000, &[blue, blue])],
            ),
        ),
        &style,
    ));
    let detail = table_of(&presentation).1;
    let red = ("FF0000".to_owned(), Some(12_700));
    assert_eq!(stroke(detail.cell_borders[0][0].bottom), red);
    assert_eq!(stroke(detail.cell_borders[1][0].top), red);
    assert_eq!(stroke(detail.cell_borders[0][0].right), red);
    assert_eq!(stroke(detail.cell_borders[0][1].left), red);
}
