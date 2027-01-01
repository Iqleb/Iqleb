use iqleb_core::rich_content::{
    GradientFill, GradientFocus, GradientPathKind, GradientShape, GradientStop,
    ModelValidationError, ObjectContent, Presentation, RgbColor, ShapeFill, SlideElement,
    MAX_GRADIENT_STOPS,
};
use iqleb_core::slide_render::{Op, RasterImage, ShadingGeometry, ShadingOp};
use iqleb_core::ConversionCancellation;

use super::support::{
    deck_with_slide, named, read_parts, scene_of, set, table_xml, text_of, with_table_styles,
};

const FRAME: (f32, f32, f32, f32) = (100.0, 50.0, 200.0, 100.0);
const RED: RgbColor = RgbColor {
    red: 255,
    green: 0,
    blue: 0,
};
const BLUE: RgbColor = RgbColor {
    red: 0,
    green: 0,
    blue: 255,
};
const RED_TO_BLUE: &str = r#"<a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst>"#;

fn linear(angle: i64) -> String {
    format!(r#"<a:gradFill>{RED_TO_BLUE}<a:lin ang="{angle}" scaled="0"/></a:gradFill>"#)
}

fn circle() -> String {
    format!(
        r#"<a:gradFill>{RED_TO_BLUE}<a:path path="circle"><a:fillToRect l="50000" t="50000" r="50000" b="50000"/></a:path></a:gradFill>"#
    )
}

fn shape_xml(fill: &str) -> String {
    let [x, y, w, h] = [FRAME.0, FRAME.1, FRAME.2, FRAME.3].map(|value| (value * 12_700.0) as i64);
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="10" name="Shape"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>{fill}</p:spPr></p:sp>"#
    )
}

fn background_xml(fill: &str) -> String {
    format!("<p:bg><p:bgPr>{fill}<a:effectLst/></p:bgPr></p:bg>")
}

fn shape_deck(fill: &str) -> Presentation {
    read_parts(&deck_with_slide("", &shape_xml(fill)))
}

fn fill_of(presentation: &Presentation) -> ShapeFill {
    match &named(presentation, 0, "Shape").content {
        ObjectContent::Shape(shape) => shape.fill.clone(),
        other => panic!("not a shape: {other:?}"),
    }
}

fn gradient_of(presentation: &Presentation) -> GradientFill {
    match fill_of(presentation) {
        ShapeFill::Gradient(gradient) => gradient,
        other => panic!("not a gradient: {other:?}"),
    }
}

fn shadings(presentation: &Presentation) -> Vec<ShadingOp> {
    scene_of(presentation).pages[0]
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Shading(shading) => Some(shading.clone()),
            _ => None,
        })
        .collect()
}

fn raster(presentation: &Presentation) -> RasterImage {
    scene_of(presentation)
        .rasterise(0, 96.0, &ConversionCancellation::new())
        .expect("the slide rasterises")
}

fn pixel(image: &RasterImage, x_pt: f32, y_pt: f32) -> [u8; 4] {
    let at = (((y_pt * 96.0 / 72.0) as usize) * image.width as usize
        + (x_pt * 96.0 / 72.0) as usize)
        * 4;
    [
        image.rgba[at],
        image.rgba[at + 1],
        image.rgba[at + 2],
        image.rgba[at + 3],
    ]
}

fn near(actual: (f32, f32), expected: (f32, f32)) {
    assert!(
        (actual.0 - expected.0).abs() < 0.05 && (actual.1 - expected.1).abs() < 0.05,
        "{actual:?} != {expected:?}"
    );
}

#[test]
fn a_linear_gradient_fill_keeps_its_stops_and_angle() {
    let presentation = shape_deck(
        r#"<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="40000"><a:srgbClr val="00FF00"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst><a:lin ang="5400000" scaled="1"/></a:gradFill>"#,
    );
    let gradient = gradient_of(&presentation);
    let positions: Vec<u32> = gradient
        .stops
        .iter()
        .map(|stop| stop.position_thousandths)
        .collect();
    assert_eq!(positions, [0, 40_000, 100_000]);
    assert_eq!(gradient.stops[0].color, RED);
    assert_eq!(gradient.stops[2].color, BLUE);
    assert_eq!(
        gradient.shape,
        GradientShape::Linear {
            angle_60000ths: 5_400_000
        }
    );
}

#[test]
fn a_path_gradient_fill_keeps_its_kind_and_focus() {
    let presentation = shape_deck(&format!(
        r#"<a:gradFill>{RED_TO_BLUE}<a:path path="rect"><a:fillToRect l="25000" t="0" r="75000" b="100000"/></a:path></a:gradFill>"#
    ));
    assert_eq!(
        gradient_of(&presentation).shape,
        GradientShape::Path {
            kind: GradientPathKind::Rectangle,
            focus: GradientFocus {
                left_thousandths: 25_000,
                top_thousandths: 0,
                right_thousandths: 75_000,
                bottom_thousandths: 100_000,
            }
        }
    );
    assert!(matches!(
        gradient_of(&shape_deck(&circle())).shape,
        GradientShape::Path {
            kind: GradientPathKind::Circle,
            ..
        }
    ));
}

#[test]
fn stop_colours_resolve_through_the_theme_and_the_master_colour_map() {
    let presentation = shape_deck(
        r#"<a:gradFill><a:gsLst><a:gs pos="0"><a:schemeClr val="accent1"/></a:gs><a:gs pos="100000"><a:schemeClr val="bg1"/></a:gs></a:gsLst><a:lin ang="0"/></a:gradFill>"#,
    );
    let colors = &presentation.themes[0].colors;
    let gradient = gradient_of(&presentation);
    assert_eq!(gradient.stops[0].color, colors["accent1"]);
    assert_eq!(gradient.stops[1].color, colors["lt1"]);
}

#[test]
fn a_slide_background_gradient_is_drawn_behind_everything() {
    let presentation = read_parts(&deck_with_slide(&background_xml(&linear(5_400_000)), ""));
    assert!(matches!(
        presentation.slides[0].background,
        Some(ShapeFill::Gradient(_))
    ));
    let scene = scene_of(&presentation);
    assert!(matches!(scene.pages[0].ops.first(), Some(Op::Shading(_))));
    assert!(scene.report.downgrades.is_empty());
    let image = raster(&presentation);
    let top = pixel(&image, 480.0, 2.0);
    let bottom = pixel(&image, 480.0, 536.0);
    assert!(top[0] > 240 && top[2] < 15, "{top:?}");
    assert!(bottom[2] > 240 && bottom[0] < 15, "{bottom:?}");
}

#[test]
fn a_master_background_gradient_is_inherited() {
    let mut deck = deck_with_slide("", "");
    let master = text_of(&deck, "ppt/slideMasters/slideMaster1.xml").replacen(
        r#"<p:cSld name="Office Theme">"#,
        &format!(
            r#"<p:cSld name="Office Theme">{}"#,
            background_xml(&linear(0))
        ),
        1,
    );
    set(&mut deck, "ppt/slideMasters/slideMaster1.xml", master);
    let presentation = read_parts(&deck);
    assert!(matches!(
        presentation.slides[0].background,
        Some(ShapeFill::Gradient(_))
    ));
    assert_eq!(shadings(&presentation).len(), 1);
}

#[test]
fn a_background_reference_to_a_gradient_theme_style_uses_the_reference_colour() {
    let background = r#"<p:bg><p:bgRef idx="1002"><a:srgbClr val="FF0000"/></p:bgRef></p:bg>"#;
    let mut deck = deck_with_slide(background, "");
    let theme = text_of(&deck, "ppt/theme/theme1.xml").replacen(
        r#"<a:fmtScheme name="x"/>"#,
        r#"<a:fmtScheme name="x"><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:gradFill><a:gsLst><a:gs pos="0"><a:schemeClr val="phClr"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst><a:lin ang="5400000"/></a:gradFill></a:bgFillStyleLst></a:fmtScheme>"#,
        1,
    );
    set(&mut deck, "ppt/theme/theme1.xml", theme);
    let presentation = read_parts(&deck);
    let Some(ShapeFill::Gradient(gradient)) = &presentation.slides[0].background else {
        panic!("not a gradient: {:?}", presentation.slides[0].background);
    };
    assert_eq!(gradient.stops[0].color, RED);
    assert_eq!(gradient.stops[1].color, BLUE);
}

#[test]
fn a_table_cell_gradient_is_read_and_drawn_under_the_cell_border() {
    let deck = deck_with_slide(
        "",
        &table_xml(
            10,
            (50.0, 50.0, 400.0, 130.0),
            ">",
            &[2_540_000, 2_540_000],
            &[(1_270_000, &[&linear(0), ""])],
        ),
    );
    let presentation = read_parts(&deck);
    let detail = match &named(&presentation, 0, "Table 10").detail.table {
        Some(detail) => detail.clone(),
        None => panic!("no table detail"),
    };
    assert!(detail.cell_gradients[0][0].is_some());
    assert!(detail.cell_gradients[0][1].is_none());
    assert_eq!(detail.cell_fills[0][0], None);
    let ops = &scene_of(&presentation).pages[0].ops;
    let shaded = ops
        .iter()
        .position(|op| matches!(op, Op::Shading(_)))
        .expect("the cell is shaded");
    assert!(matches!(ops[shaded + 1], Op::Path(_)));
    assert_eq!(
        ops.iter().filter(|op| matches!(op, Op::Shading(_))).count(),
        1
    );
}

#[test]
fn stops_are_counted_clamped_and_sorted() {
    let many: String = (0..40)
        .map(|index| {
            format!(
                r#"<a:gs pos="{}"><a:srgbClr val="FF0000"/></a:gs>"#,
                index * 1000
            )
        })
        .collect();
    let gradient = gradient_of(&shape_deck(&format!(
        r#"<a:gradFill><a:gsLst>{many}</a:gsLst><a:lin ang="0"/></a:gradFill>"#
    )));
    assert_eq!(gradient.stops.len(), MAX_GRADIENT_STOPS);
    assert!(gradient.in_range());

    let clamped = gradient_of(&shape_deck(
        r#"<a:gradFill><a:gsLst><a:gs pos="900000"><a:srgbClr val="0000FF"/></a:gs><a:gs pos="-5"><a:srgbClr val="FF0000"/></a:gs></a:gsLst><a:lin ang="0"/></a:gradFill>"#,
    ));
    assert_eq!(
        clamped.stops,
        vec![
            GradientStop {
                position_thousandths: 0,
                color: RED
            },
            GradientStop {
                position_thousandths: 100_000,
                color: BLUE
            }
        ]
    );
}

#[test]
fn angles_and_focus_are_normalised() {
    let wrapped = |angle: i64| match gradient_of(&shape_deck(&linear(angle))).shape {
        GradientShape::Linear { angle_60000ths } => angle_60000ths,
        other => panic!("not linear: {other:?}"),
    };
    assert_eq!(wrapped(25_000_000), 3_400_000);
    assert_eq!(wrapped(-5_400_000), 16_200_000);
    assert_eq!(wrapped(21_600_000), 0);
    let focus = gradient_of(&shape_deck(&format!(
        r#"<a:gradFill>{RED_TO_BLUE}<a:path path="circle"><a:fillToRect l="300000" t="-1" r="50000"/></a:path></a:gradFill>"#
    )));
    assert_eq!(
        focus.shape,
        GradientShape::Path {
            kind: GradientPathKind::Circle,
            focus: GradientFocus {
                left_thousandths: 100_000,
                top_thousandths: 0,
                right_thousandths: 50_000,
                bottom_thousandths: 50_000,
            }
        }
    );
}

#[test]
fn a_gradient_with_one_stop_is_a_solid_fill_and_one_without_is_no_fill() {
    let one = shape_deck(
        r#"<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs></a:gsLst><a:lin ang="0"/></a:gradFill>"#,
    );
    assert_eq!(fill_of(&one), ShapeFill::Solid(RED));
    let none = shape_deck(r#"<a:gradFill><a:gsLst/></a:gradFill>"#);
    assert_eq!(fill_of(&none), ShapeFill::None);
}

#[test]
fn a_linear_gradient_runs_across_the_frame_at_its_angle() {
    let at = |angle: i64| match shadings(&shape_deck(&linear(angle)))[0].geometry {
        ShadingGeometry::Axial { from, to } => (from, to),
        other => panic!("not axial: {other:?}"),
    };
    let (from, to) = at(0);
    near(from, (100.0, 100.0));
    near(to, (300.0, 100.0));
    let (from, to) = at(5_400_000);
    near(from, (200.0, 50.0));
    near(to, (200.0, 150.0));
    let (from, to) = at(2_700_000);
    near(from, (125.0, 25.0));
    near(to, (275.0, 175.0));
}

#[test]
fn a_path_gradient_is_drawn_radially_from_its_focus_to_the_farthest_corner() {
    let shading = shadings(&shape_deck(&circle())).remove(0);
    let ShadingGeometry::Radial { center, radius } = shading.geometry else {
        panic!("not radial: {:?}", shading.geometry);
    };
    near(center, (200.0, 100.0));
    assert!((radius - 111.803).abs() < 0.05, "{radius}");
    assert_eq!(shading.stops, vec![(0.0, RED), (1.0, BLUE)]);
}

#[test]
fn a_rectangular_gradient_is_reported_as_drawn_circular() {
    let presentation = shape_deck(&format!(
        r#"<a:gradFill>{RED_TO_BLUE}<a:path path="rect"/></a:gradFill>"#
    ));
    let scene = scene_of(&presentation);
    assert_eq!(
        scene
            .report
            .downgrades
            .get("rectangular gradient (drawn circular)"),
        Some(&vec![1])
    );
    assert!(scene_of(&shape_deck(&circle()))
        .report
        .downgrades
        .is_empty());
}

#[test]
fn the_raster_back_end_blends_the_stops_across_the_shape() {
    let image = raster(&shape_deck(&linear(0)));
    let left = pixel(&image, 102.0, 100.0);
    let middle = pixel(&image, 200.0, 100.0);
    let right = pixel(&image, 298.0, 100.0);
    assert!(left[0] > 240 && left[2] < 20, "{left:?}");
    assert!(right[2] > 240 && right[0] < 20, "{right:?}");
    assert!(
        (110..145).contains(&middle[0]) && (110..145).contains(&middle[2]),
        "{middle:?}"
    );
    assert_eq!(pixel(&image, 50.0, 100.0), [255, 255, 255, 255]);

    let radial = raster(&shape_deck(&circle()));
    let center = pixel(&radial, 200.0, 100.0);
    let corner = pixel(&radial, 102.0, 52.0);
    assert!(center[0] > 235 && center[2] < 25, "{center:?}");
    assert!(corner[2] > 220 && corner[0] < 40, "{corner:?}");
}

#[test]
fn the_pdf_back_end_writes_axial_and_radial_shadings() {
    let axial = shape_deck(&linear(0));
    let bytes = scene_of(&axial)
        .write_pdf(Vec::new(), &ConversionCancellation::new())
        .expect("writes");
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/ShadingType 2"), "axial shading");
    assert!(text.contains("/Shading << /Sh0 "), "shading resource");
    assert!(text.contains("/Extend [true true]"));
    assert!(!text.contains("/ShadingType 3"));
    let bytes = scene_of(&shape_deck(&circle()))
        .write_pdf(Vec::new(), &ConversionCancellation::new())
        .expect("writes");
    assert!(String::from_utf8_lossy(&bytes).contains("/ShadingType 3"));
}

#[test]
fn a_hard_edge_between_two_stops_at_one_position_stays_a_hard_edge_in_the_pdf() {
    let presentation = shape_deck(
        r#"<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="50000"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="50000"><a:srgbClr val="0000FF"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst><a:lin ang="0"/></a:gradFill>"#,
    );
    let bytes = scene_of(&presentation)
        .write_pdf(Vec::new(), &ConversionCancellation::new())
        .expect("writes");
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/Bounds [0.5]"), "{text}");
    assert!(text.contains("/C0 [1 0 0] /C1 [1 0 0]"));
    assert!(text.contains("/C0 [0 0 1] /C1 [0 0 1]"));
    let image = raster(&presentation);
    assert!(pixel(&image, 150.0, 100.0)[0] > 240);
    assert!(pixel(&image, 250.0, 100.0)[2] > 240);
}

#[test]
fn a_gradient_table_style_cell_is_unaffected_by_other_style_fills() {
    let styles = r#"<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{AAAA}"><a:tblStyle styleId="{AAAA}" styleName="x"><a:wholeTbl><a:tcStyle><a:fill><a:solidFill><a:srgbClr val="00FF00"/></a:solidFill></a:fill></a:tcStyle></a:wholeTbl></a:tblStyle></a:tblStyleLst>"#;
    let deck = with_table_styles(
        deck_with_slide(
            "",
            &table_xml(
                10,
                (50.0, 50.0, 400.0, 130.0),
                r#"><a:tableStyleId>{AAAA}</a:tableStyleId>"#,
                &[2_540_000],
                &[(1_270_000, &[&linear(0)])],
            ),
        ),
        styles,
    );
    let presentation = read_parts(&deck);
    let ops = &scene_of(&presentation).pages[0].ops;
    assert!(ops.iter().any(|op| matches!(op, Op::Shading(_))));
    assert!(ops
        .iter()
        .all(|op| !matches!(op, Op::Path(path) if path.fill.is_some())));
}

fn edited(edit: impl Fn(&mut GradientFill)) -> Result<(), ModelValidationError> {
    let mut presentation = shape_deck(&linear(0));
    for element in &mut presentation.slides[0].elements {
        if let SlideElement::Object(object) = element {
            if let ObjectContent::Shape(shape) = &mut object.content {
                if let ShapeFill::Gradient(gradient) = &mut shape.fill {
                    edit(gradient);
                }
            }
        }
    }
    presentation.validate()
}

#[test]
fn a_model_with_an_out_of_range_gradient_is_refused() {
    assert_eq!(edited(|_| {}), Ok(()));
    let refused = Err(ModelValidationError::GradientOutOfRange { slide: 0 });
    let stop = GradientStop {
        position_thousandths: 0,
        color: RED,
    };
    assert_eq!(edited(|gradient| gradient.stops.truncate(1)), refused);
    assert_eq!(
        edited(|gradient| gradient.stops = vec![stop; MAX_GRADIENT_STOPS + 1]),
        refused
    );
    assert_eq!(
        edited(|gradient| gradient.stops[1].position_thousandths = 100_001),
        refused
    );
    assert_eq!(
        edited(|gradient| gradient.stops[0].position_thousandths = 100_000),
        Ok(())
    );
    assert_eq!(
        edited(|gradient| gradient.stops[1].position_thousandths = 0),
        Ok(())
    );
    assert_eq!(
        edited(|gradient| {
            gradient.stops[0].position_thousandths = 60_000;
            gradient.stops[1].position_thousandths = 50_000;
        }),
        refused
    );
    assert_eq!(
        edited(|gradient| {
            gradient.shape = GradientShape::Linear {
                angle_60000ths: 21_600_000,
            }
        }),
        refused
    );
    assert_eq!(
        edited(|gradient| {
            gradient.shape = GradientShape::Path {
                kind: GradientPathKind::Shape,
                focus: GradientFocus {
                    left_thousandths: 0,
                    top_thousandths: 0,
                    right_thousandths: 100_001,
                    bottom_thousandths: 0,
                },
            }
        }),
        refused
    );
}

#[test]
fn a_slide_background_or_table_cell_gradient_out_of_range_is_refused() {
    let refused = Err(ModelValidationError::GradientOutOfRange { slide: 0 });
    let mut background = read_parts(&deck_with_slide(&background_xml(&linear(0)), ""));
    let Some(ShapeFill::Gradient(gradient)) = &mut background.slides[0].background else {
        panic!("not a gradient");
    };
    gradient.stops.truncate(1);
    assert_eq!(background.validate(), refused);

    let mut table = read_parts(&deck_with_slide(
        "",
        &table_xml(
            10,
            (50.0, 50.0, 400.0, 130.0),
            ">",
            &[2_540_000],
            &[(1_270_000, &[&linear(0)])],
        ),
    ));
    assert_eq!(table.validate(), Ok(()));
    let SlideElement::Object(object) = &mut table.slides[0].elements[0] else {
        panic!("not an object");
    };
    let detail = object.detail.table.as_mut().expect("table detail");
    detail.cell_gradients[0][0]
        .as_mut()
        .expect("gradient")
        .stops
        .clear();
    assert_eq!(table.validate(), refused);
}
