use iqleb_core::rich_content::{
    ModelValidationError, ObjectContent, PictureCrop, Presentation, SlideElement, SlideObject,
    SlideParagraph, TabAlignment, TabStop, TableDetail, MAX_BASELINE_THOUSANDTHS,
    MAX_TAB_POSITION_EMU, MAX_TAB_STOPS,
};

use super::support::{
    deck_with_slide, objects, paragraphs, picture_xml, read_parts, table_xml, text_shape,
    with_image, with_table_styles,
};

const FRAME: (f32, f32, f32, f32) = (50.0, 50.0, 400.0, 130.0);

fn paragraph(properties: &str, run: &str) -> Presentation {
    let xml = format!(
        r#"<a:p><a:pPr {properties}</a:pPr><a:r><a:rPr lang="en-US" sz="2000" {run}/><a:t>x</a:t></a:r></a:p>"#
    );
    read_parts(&deck_with_slide("", &text_shape(10, FRAME, "", &xml)))
}

fn first_paragraph(presentation: &Presentation) -> &SlideParagraph {
    &paragraphs(objects(presentation, 0)[0])[0]
}

#[test]
fn a_baseline_is_clamped_to_one_hundred_percent() {
    let up = paragraph(">", r#"baseline="500000""#);
    assert_eq!(
        first_paragraph(&up).run_details[0].baseline_thousandths,
        MAX_BASELINE_THOUSANDTHS
    );
    let down = paragraph(">", r#"baseline="-500000""#);
    assert_eq!(
        first_paragraph(&down).run_details[0].baseline_thousandths,
        -MAX_BASELINE_THOUSANDTHS
    );
    assert_eq!(up.validate(), Ok(()));
    assert_eq!(down.validate(), Ok(()));
}

#[test]
fn a_run_inherits_the_baseline_of_its_list_style() {
    let xml = r#"<a:p><a:r><a:rPr lang="en-US"/><a:t>x</a:t></a:r></a:p>"#;
    let shape = text_shape(10, FRAME, "", xml).replace(
        "<a:lstStyle/>",
        r#"<a:lstStyle><a:lvl1pPr><a:defRPr baseline="30000"/></a:lvl1pPr></a:lstStyle>"#,
    );
    let presentation = read_parts(&deck_with_slide("", &shape));
    assert_eq!(
        first_paragraph(&presentation).run_details[0].baseline_thousandths,
        30_000
    );
}

#[test]
fn tab_stops_are_sorted_bounded_and_negative_ones_dropped() {
    let stops: String = (0..40)
        .rev()
        .map(|index| format!(r#"<a:tab pos="{}" algn="r"/>"#, index * 100_000 + 1))
        .collect();
    let presentation = paragraph(
        &format!(
            r#"><a:tabLst><a:tab pos="-5" algn="l"/><a:tab pos="999999999999" algn="ctr"/>{stops}</a:tabLst>"#
        ),
        "",
    );
    let tabs = &first_paragraph(&presentation).tab_stops;
    assert_eq!(tabs.len(), MAX_TAB_STOPS);
    assert!(tabs
        .windows(2)
        .all(|pair| pair[0].position_emu < pair[1].position_emu));
    assert!(tabs.iter().all(|stop| stop.position_emu >= 0));
    assert_eq!(tabs[0].alignment, TabAlignment::Right);
    assert_eq!(presentation.validate(), Ok(()));
    let clamped = paragraph(
        r#"><a:tabLst><a:tab pos="999999999999" algn="dec"/></a:tabLst>"#,
        "",
    );
    let stop = first_paragraph(&clamped).tab_stops[0];
    assert_eq!(stop.position_emu, MAX_TAB_POSITION_EMU);
    assert_eq!(stop.alignment, TabAlignment::Decimal);
}

#[test]
fn a_list_style_tab_stop_is_inherited_and_a_paragraph_list_replaces_it() {
    let xml = r#"<a:p><a:r><a:rPr lang="en-US"/><a:t>x</a:t></a:r></a:p><a:p><a:pPr><a:tabLst><a:tab pos="500" algn="l"/></a:tabLst></a:pPr><a:r><a:rPr lang="en-US"/><a:t>y</a:t></a:r></a:p>"#;
    let shape = text_shape(10, FRAME, "", xml).replace(
        "<a:lstStyle/>",
        r#"<a:lstStyle><a:lvl1pPr><a:tabLst><a:tab pos="900" algn="l"/></a:tabLst></a:lvl1pPr></a:lstStyle>"#,
    );
    let presentation = read_parts(&deck_with_slide("", &shape));
    let all = paragraphs(objects(&presentation, 0)[0]);
    assert_eq!(all[0].tab_stops[0].position_emu, 900);
    assert_eq!(all[1].tab_stops.len(), 1);
    assert_eq!(all[1].tab_stops[0].position_emu, 500);
}

fn crop_of(source: &str) -> Option<PictureCrop> {
    let deck = with_image(deck_with_slide("", &picture_xml(10, FRAME, source)));
    let presentation = read_parts(&deck);
    assert_eq!(presentation.validate(), Ok(()));
    objects(&presentation, 0)[0].detail.crop
}

#[test]
fn a_picture_crop_is_read_in_thousandths_of_a_percent() {
    assert_eq!(
        crop_of(r#"<a:srcRect l="10000" t="20000" r="30000" b="40000"/>"#),
        Some(PictureCrop {
            left_thousandths: 10_000,
            top_thousandths: 20_000,
            right_thousandths: 30_000,
            bottom_thousandths: 40_000,
        })
    );
}

#[test]
fn a_negative_or_empty_crop_is_ignored() {
    assert_eq!(crop_of(""), None);
    assert_eq!(crop_of(r#"<a:srcRect/>"#), None);
    assert_eq!(crop_of(r#"<a:srcRect l="-20000" t="-1"/>"#), None);
}

#[test]
fn a_crop_that_leaves_no_picture_is_dropped_with_a_note() {
    let deck = with_image(deck_with_slide(
        "",
        &picture_xml(10, FRAME, r#"<a:srcRect l="60000" r="40000"/>"#),
    ));
    let presentation = read_parts(&deck);
    assert_eq!(objects(&presentation, 0)[0].detail.crop, None);
    assert!(presentation
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "picture crop"));
    assert_eq!(crop_of(r#"<a:srcRect l="900000"/>"#), None);
}

fn table_detail(
    properties: &str,
    grid: &[i64],
    rows: &[(i64, &[&str])],
) -> (Presentation, TableDetail) {
    let deck = deck_with_slide("", &table_xml(10, FRAME, properties, grid, rows));
    let presentation = read_parts(&deck);
    assert_eq!(presentation.validate(), Ok(()));
    let detail = objects(&presentation, 0)[0]
        .detail
        .table
        .clone()
        .expect("table detail");
    (presentation, detail)
}

#[test]
fn table_extents_are_read_and_clamped() {
    let (_, detail) = table_detail(
        ">",
        &[1_000, 99_999_999_999],
        &[(-5, &["", ""]), (7_000, &["", ""])],
    );
    assert_eq!(detail.column_widths_emu[0], 1_000);
    assert_eq!(
        detail.column_widths_emu[1],
        iqleb_core::rich_content::MAX_TABLE_EXTENT_EMU
    );
    assert_eq!(detail.row_heights_emu, [0, 7_000]);
}

#[test]
fn a_grid_that_disagrees_with_the_cells_is_not_used() {
    let (_, detail) = table_detail(">", &[1_000], &[(1_000, &["", ""])]);
    assert_eq!(detail.column_widths_emu, [0, 0]);
}

#[test]
fn a_short_row_is_padded_and_has_fills_for_every_column() {
    let (_, detail) = table_detail(">", &[1_000, 1_000], &[(1_000, &["", ""]), (1_000, &[""])]);
    assert_eq!(detail.cell_fills.len(), 2);
    assert!(detail.cell_fills.iter().all(|row| row.len() == 2));
}

#[test]
fn explicit_cell_fills_beat_the_table_style() {
    let styles = r#"<?xml version="1.0"?><a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{A}"><a:tblStyle styleId="{A}" styleName="T"><a:wholeTbl><a:tcStyle><a:fill><a:solidFill><a:srgbClr val="EEEEEE"/></a:solidFill></a:fill></a:tcStyle></a:wholeTbl></a:tblStyle></a:tblStyleLst>"#;
    let deck = with_table_styles(
        deck_with_slide(
            "",
            &table_xml(
                10,
                FRAME,
                r#"><a:tableStyleId>{A}</a:tableStyleId>"#,
                &[1_000, 1_000, 1_000],
                &[(
                    1_000,
                    &[
                        r#"<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill>"#,
                        "<a:noFill/>",
                        "",
                    ],
                )],
            ),
        ),
        styles,
    );
    let presentation = read_parts(&deck);
    let fills = &objects(&presentation, 0)[0]
        .detail
        .table
        .as_ref()
        .unwrap()
        .cell_fills[0];
    assert_eq!(fills[0].map(|c| c.red), Some(255));
    assert_eq!(fills[1], None);
    assert_eq!(fills[2].map(|c| c.red), Some(0xEE));
}

#[test]
fn the_default_medium_style_is_filled_from_the_accent_colour() {
    let (_, detail) = table_detail(
        r#"firstRow="1" bandRow="1"><a:tableStyleId>{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}</a:tableStyleId>"#,
        &[1_000],
        &[(1_000, &[""]), (1_000, &[""]), (1_000, &[""])],
    );
    let [header, band, plain] = [0, 1, 2].map(|row| detail.cell_fills[row][0]);
    let (header, band, plain) = (header.unwrap(), band.unwrap(), plain.unwrap());
    assert!(header.red < band.red && band.red < plain.red);
}

#[test]
fn an_unknown_table_style_adds_no_fill() {
    let (_, detail) = table_detail(
        r#"firstRow="1"><a:tableStyleId>{00000000-0000-0000-0000-000000000000}</a:tableStyleId>"#,
        &[1_000],
        &[(1_000, &[""])],
    );
    assert_eq!(detail.cell_fills[0][0], None);
}

fn valid() -> Presentation {
    let deck = with_image(deck_with_slide(
        "",
        &format!(
            "{}{}{}",
            text_shape(
                10,
                FRAME,
                "",
                r#"<a:p><a:r><a:rPr lang="en-US"/><a:t>x</a:t></a:r></a:p>"#
            ),
            picture_xml(11, FRAME, r#"<a:srcRect l="1000"/>"#),
            table_xml(12, FRAME, ">", &[1_000], &[(1_000, &[""])]),
        ),
    ));
    read_parts(&deck)
}

fn validated(
    base: &Presentation,
    index: usize,
    change: impl FnOnce(&mut SlideObject),
) -> Result<(), ModelValidationError> {
    let mut changed = base.clone();
    match &mut changed.slides[0].elements[index] {
        SlideElement::Object(object) => change(object),
        other => panic!("{other:?}"),
    }
    changed.validate()
}

fn validated_paragraph(
    base: &Presentation,
    change: impl FnOnce(&mut SlideParagraph),
) -> Result<(), ModelValidationError> {
    validated(base, 0, |object| match &mut object.content {
        ObjectContent::Shape(shape) => change(&mut shape.text.as_mut().unwrap().paragraphs[0]),
        other => panic!("{other:?}"),
    })
}

fn validated_table(
    base: &Presentation,
    change: impl FnOnce(&mut TableDetail),
) -> Result<(), ModelValidationError> {
    validated(base, 2, |object| {
        change(object.detail.table.as_mut().unwrap())
    })
}

#[test]
fn validation_refuses_out_of_range_constructs() {
    let base = valid();
    assert_eq!(base.validate(), Ok(()));
    assert_eq!(
        validated_paragraph(&base, |paragraph| {
            paragraph.run_details[0].baseline_thousandths = MAX_BASELINE_THOUSANDTHS + 1;
        }),
        Err(ModelValidationError::BaselineOutOfRange { slide: 0 })
    );
    for (position_emu, count) in [(MAX_TAB_POSITION_EMU + 1, 1), (1, MAX_TAB_STOPS + 1)] {
        let stop = TabStop {
            position_emu,
            alignment: TabAlignment::Left,
        };
        assert_eq!(
            validated_paragraph(&base, |paragraph| paragraph.tab_stops = vec![stop; count]),
            Err(ModelValidationError::TabStopOutOfRange { slide: 0 }),
            "{count} at {position_emu}"
        );
    }
    for crop in [
        PictureCrop {
            left_thousandths: 100_001,
            ..PictureCrop::default()
        },
        PictureCrop {
            top_thousandths: 50_000,
            bottom_thousandths: 50_000,
            ..PictureCrop::default()
        },
        PictureCrop {
            left_thousandths: 50_000,
            right_thousandths: 50_000,
            ..PictureCrop::default()
        },
    ] {
        assert_eq!(
            validated(&base, 1, |object| object.detail.crop = Some(crop)),
            Err(ModelValidationError::CropOutOfRange { slide: 0 })
        );
    }

    let invalid = Err(ModelValidationError::TableLayoutInvalid { slide: 0 });
    assert_eq!(
        validated_table(&base, |table| table.column_widths_emu.push(1)),
        invalid
    );
    assert_eq!(
        validated_table(&base, |table| table.row_heights_emu[0] = -1),
        invalid
    );
    assert_eq!(
        validated_table(&base, |table| table.cell_fills.clear()),
        invalid
    );
}
