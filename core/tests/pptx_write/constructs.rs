use iqleb_core::rich_content::{
    GradientFill, GradientFocus, GradientPathKind, GradientShape, GradientStop, ObjectContent,
    PictureCrop, RgbColor, ShapeFill, SlideObject, TabAlignment, TabStop,
};

use super::support::{assert_slides_round_trip, corpus, edit_objects, modelled, read};

const CROP: PictureCrop = PictureCrop {
    left_thousandths: 10_000,
    top_thousandths: 20_000,
    right_thousandths: 30_000,
    bottom_thousandths: 5_000,
};

fn decorate(objects: &mut [SlideObject], touched: &mut (usize, usize, usize)) {
    for object in objects {
        match &mut object.content {
            ObjectContent::Group(children) => decorate(children, touched),
            ObjectContent::Picture(_) => {
                object.detail.crop = Some(CROP);
                touched.0 += 1;
            }
            ObjectContent::Shape(shape) => {
                for paragraph in shape.text.iter_mut().flat_map(|body| &mut body.paragraphs) {
                    if let Some(detail) = paragraph.run_details.first_mut() {
                        detail.baseline_thousandths = -25_000;
                        paragraph.tab_stops = vec![
                            TabStop {
                                position_emu: 1_270_000,
                                alignment: TabAlignment::Left,
                            },
                            TabStop {
                                position_emu: 2_540_000,
                                alignment: TabAlignment::Decimal,
                            },
                        ];
                        touched.1 += 1;
                    }
                }
            }
            ObjectContent::Table(_) => touched.2 += 1,
            ObjectContent::Unsupported(_) => {}
        }
    }
}

#[test]
fn crop_baseline_tab_stops_and_table_layout_round_trip_through_the_writer() {
    let mut touched = (0, 0, 0);
    for deck in corpus() {
        let mut model = modelled(&read(&deck));
        for slide in &mut model.slides {
            edit_objects(slide, |objects| decorate(objects, &mut touched));
        }
        assert_slides_round_trip(&model, &deck);
    }
    assert!(
        touched.0 > 0 && touched.1 > 0 && touched.2 > 0,
        "{touched:?}"
    );
}

fn gradient(shape: GradientShape) -> GradientFill {
    GradientFill {
        stops: vec![
            GradientStop {
                position_thousandths: 0,
                color: RgbColor {
                    red: 255,
                    green: 0,
                    blue: 0,
                },
            },
            GradientStop {
                position_thousandths: 35_000,
                color: RgbColor {
                    red: 0,
                    green: 128,
                    blue: 0,
                },
            },
            GradientStop {
                position_thousandths: 100_000,
                color: RgbColor {
                    red: 0,
                    green: 0,
                    blue: 255,
                },
            },
        ],
        shape,
    }
}

fn shade(objects: &mut [SlideObject], touched: &mut (usize, usize)) {
    for object in objects {
        match &mut object.content {
            ObjectContent::Group(children) => shade(children, touched),
            ObjectContent::Shape(shape) => {
                shape.fill = ShapeFill::Gradient(gradient(if touched.0.is_multiple_of(2) {
                    GradientShape::Linear {
                        angle_60000ths: 2_700_000,
                    }
                } else {
                    GradientShape::Path {
                        kind: GradientPathKind::Rectangle,
                        focus: GradientFocus {
                            left_thousandths: 20_000,
                            top_thousandths: 30_000,
                            right_thousandths: 80_000,
                            bottom_thousandths: 70_000,
                        },
                    }
                }));
                touched.0 += 1;
            }
            ObjectContent::Table(table) => {
                let columns = table.rows.first().map_or(0, |row| row.cells.len());
                if let Some(detail) = &mut object.detail.table {
                    detail.cell_fills = vec![vec![None; columns]; table.rows.len()];
                    detail.cell_gradients =
                        vec![
                            vec![
                                Some(gradient(GradientShape::Linear { angle_60000ths: 0 }));
                                columns
                            ];
                            table.rows.len()
                        ];
                    touched.1 += 1;
                }
            }
            _ => {}
        }
    }
}

#[test]
fn gradient_fills_round_trip_through_the_writer() {
    let mut touched = (0, 0);
    let mut backgrounds = 0;
    for deck in corpus() {
        let mut model = modelled(&read(&deck));
        for slide in &mut model.slides {
            slide.background = Some(ShapeFill::Gradient(gradient(GradientShape::Linear {
                angle_60000ths: 5_400_000,
            })));
            backgrounds += 1;
            edit_objects(slide, |objects| shade(objects, &mut touched));
        }
        assert_eq!(model.validate(), Ok(()));
        assert_slides_round_trip(&model, &deck);
    }
    assert!(
        touched.0 > 0 && touched.1 > 0 && backgrounds > 0,
        "{touched:?}"
    );
}
