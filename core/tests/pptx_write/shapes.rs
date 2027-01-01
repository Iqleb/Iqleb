use iqleb_core::rich_content::{
    read_pptx, write_pptx, AutoFit, Bullet, CanvasRect, CanvasSize, ObjectContent, ObjectDetail,
    ObjectFrame, Paragraph, Presentation, PresetGeometry, Run, ShapeContent, ShapeFill,
    ShapeGeometry, Slide, SlideElement, SlideObject, SlideParagraph, TextBody,
};

fn text_box(text: &str) -> SlideObject {
    SlideObject {
        id: Some(2),
        name: Some("Text".to_owned()),
        frame: ObjectFrame {
            bounds: Some(CanvasRect {
                x_emu: 914_400,
                y_emu: 914_400,
                width_emu: 2_743_200,
                height_emu: 457_200,
            }),
            ..ObjectFrame::default()
        },
        content: ObjectContent::Shape(ShapeContent {
            geometry: ShapeGeometry::Preset(PresetGeometry::Rectangle),
            fill: ShapeFill::None,
            stroke: None,
            text: Some(TextBody {
                paragraphs: vec![SlideParagraph {
                    paragraph: Paragraph {
                        runs: vec![Run {
                            text: text.to_owned(),
                            ..Run::default()
                        }],
                        ..Paragraph::default()
                    },
                    bullet: Bullet::None,
                    run_details: vec![Default::default()],
                    ..SlideParagraph::default()
                }],
                autofit: AutoFit::None,
                ..TextBody::default()
            }),
            placeholder: None,
        }),
        detail: ObjectDetail::default(),
    }
}

fn deck(slides: usize) -> Presentation {
    Presentation {
        slide_size: Some(CanvasSize {
            width_emu: 9_144_000,
            height_emu: 6_858_000,
        }),
        slides: (0..slides)
            .map(|index| Slide {
                elements: vec![SlideElement::Object(Box::new(text_box(&format!(
                    "slide {index}"
                ))))],
                ..Slide::default()
            })
            .collect(),
        ..Presentation::default()
    }
}

#[test]
fn a_model_without_masters_gets_a_default_master_and_reads_back() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("deck.pptx");
    let report = write_pptx(&deck(3), &path).unwrap();
    assert_eq!(report.slides, 3);
    let reread = read_pptx(&path).unwrap().presentation;
    assert_eq!(reread.slides.len(), 3);
    assert_eq!(reread.masters.len(), 1);
    assert!(reread.slides.iter().all(|slide| slide.layout.is_some()));
}

#[test]
fn text_needing_escapes_survives_the_round_trip() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("deck.pptx");
    let text = "a < b & c > \"d\" 'e' \u{0001}مرحبا";
    write_pptx(&deck(1), &path).unwrap();
    let mut model = deck(1);
    model.slides[0].elements = vec![SlideElement::Object(Box::new(text_box(text)))];
    write_pptx(&model, &path).unwrap();
    let reread = read_pptx(&path).unwrap().presentation;
    let SlideElement::Object(object) = &reread.slides[0].elements[0] else {
        panic!("object")
    };
    let ObjectContent::Shape(shape) = &object.content else {
        panic!("shape")
    };
    let run = &shape.text.as_ref().unwrap().paragraphs[0].paragraph.runs[0];
    assert_eq!(run.text, "a < b & c > \"d\" 'e' مرحبا");
}

#[test]
fn a_slide_size_outside_the_powerpoint_range_is_refused_before_any_write() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("deck.pptx");
    let mut model = deck(1);
    model.slide_size = Some(CanvasSize {
        width_emu: 100_000_000,
        height_emu: 6_858_000,
    });
    let error = write_pptx(&model, &path).unwrap_err();
    assert_eq!(error.kind(), "limit-exceeded");
    assert!(!path.exists());
}

#[test]
fn more_slides_than_the_limit_are_refused() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("deck.pptx");
    let error = write_pptx(
        &deck(iqleb_core::rich_content::MAX_PPTX_WRITE_SLIDES + 1),
        &path,
    )
    .unwrap_err();
    assert_eq!(error.kind(), "limit-exceeded");
    assert!(!path.exists());
}

#[test]
fn insets_anchor_spacing_and_background_round_trip() {
    use iqleb_core::rich_content::{ParagraphSpacing, RgbColor, Spacing, TextAnchor, TextInsets};
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("deck.pptx");
    let mut model = deck(1);
    model.slides[0].background = Some(ShapeFill::Solid(RgbColor {
        red: 1,
        green: 2,
        blue: 3,
    }));
    let SlideElement::Object(object) = &mut model.slides[0].elements[0] else {
        panic!("object")
    };
    let ObjectContent::Shape(shape) = &mut object.content else {
        panic!("shape")
    };
    let body = shape.text.as_mut().unwrap();
    body.insets = TextInsets {
        left_emu: Some(0),
        top_emu: Some(1_000),
        right_emu: None,
        bottom_emu: Some(5),
    };
    body.anchor = Some(TextAnchor::Middle);
    body.paragraphs[0].spacing = ParagraphSpacing {
        before: Some(Spacing::Points { hundredths: 600 }),
        after: Some(Spacing::Percent {
            thousandths: 50_000,
        }),
        line: Some(Spacing::Percent {
            thousandths: 120_000,
        }),
    };
    write_pptx(&model, &path).unwrap();
    let reread = read_pptx(&path).unwrap().presentation;
    assert_eq!(reread.slides[0].background, model.slides[0].background);
    assert_eq!(reread.slides[0].elements, model.slides[0].elements);
}
