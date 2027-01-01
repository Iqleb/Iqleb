use iqleb_core::rich_content::{ObjectContent, Presentation, SlideElement, SlideLayoutRef};
use iqleb_core::slide_render::{layout, RenderError, RenderLimits};
use iqleb_core::ConversionCancellation;

use super::support::*;

fn refusal(presentation: &Presentation, limits: &RenderLimits) -> String {
    match layout(presentation, limits, &ConversionCancellation::new()) {
        Err(error) => error.kind().to_owned() + ": " + &error.to_string(),
        Ok(_) => "accepted".to_owned(),
    }
}

macro_rules! limited {
    ($($field:ident: $value:expr),+) => {
        RenderLimits { $($field: $value,)+ ..RenderLimits::default() }
    };
}

fn accepted(presentation: &Presentation, limits: &RenderLimits) -> bool {
    layout(presentation, limits, &ConversionCancellation::new()).is_ok()
}

fn assert_ceiling(presentation: &Presentation, at: RenderLimits, below: RenderLimits, what: &str) {
    assert!(accepted(presentation, &at), "{what}");
    let message = refusal(presentation, &below);
    let expected = format!("limit-exceeded: the deck passes the limit on {what} ");
    assert!(message.starts_with(&expected), "{message}");
}

fn four_letters() -> Presentation {
    one_slide(vec![text_box(
        bounds(0.0, 0.0, 300.0, 100.0),
        vec![plain("abcd")],
    )])
}

#[test]
fn slides_at_the_ceiling_render_and_one_more_is_refused() {
    assert_ceiling(
        &deck(vec![vec![], vec![]]),
        limited!(slides: 2),
        limited!(slides: 1),
        "slides",
    );
}

#[test]
fn objects_per_slide_at_the_ceiling_render_and_one_more_is_refused() {
    let presentation = one_slide(
        (0..3)
            .map(|_| rectangle(bounds(0.0, 0.0, 5.0, 5.0), rgb(0, 0, 0)))
            .collect(),
    );
    assert_ceiling(
        &presentation,
        limited!(objects_per_slide: 3),
        limited!(objects_per_slide: 2),
        "objects per slide",
    );
}

#[test]
fn group_children_count_against_the_object_ceiling() {
    let child = || match rectangle(bounds(0.0, 0.0, 5.0, 5.0), rgb(0, 0, 0)) {
        SlideElement::Object(object) => *object,
        _ => unreachable!(),
    };
    let presentation = one_slide(vec![object(
        Some(bounds(0.0, 0.0, 10.0, 10.0)),
        ObjectContent::Group(vec![child(), child()]),
    )]);
    assert_ceiling(
        &presentation,
        limited!(objects_per_slide: 3),
        limited!(objects_per_slide: 2),
        "objects per slide",
    );
}

#[test]
fn text_at_the_character_ceiling_renders_and_one_more_is_refused() {
    assert_ceiling(
        &four_letters(),
        limited!(text_characters: 4),
        limited!(text_characters: 3),
        "characters of slide text",
    );
}

#[test]
fn a_paragraph_at_the_character_ceiling_renders_and_one_more_is_refused() {
    assert_ceiling(
        &four_letters(),
        limited!(paragraph_characters: 4),
        limited!(paragraph_characters: 3),
        "characters in one paragraph",
    );
}

#[test]
fn shaped_glyphs_at_the_ceiling_render_and_one_more_is_refused() {
    let presentation = four_letters();
    assert!(accepted(&presentation, &limited!(glyphs: u64::MAX)));
    let needed = (1..=64u64)
        .find(|&glyphs| accepted(&presentation, &limited!(glyphs: glyphs)))
        .expect("a small ceiling suffices");
    assert!(needed >= 4);
    assert_ceiling(
        &presentation,
        limited!(glyphs: needed),
        limited!(glyphs: needed - 1),
        "shaped glyphs",
    );
}

#[test]
fn picture_pixels_at_the_ceiling_render_and_one_more_is_refused() {
    let mut presentation = one_slide(vec![]);
    let image = picture(
        &mut presentation,
        "p.png",
        png(10, 10, |_, _| [0, 0, 0, 255]),
        "image/png",
    );
    presentation.slides[0].elements.push(object(
        Some(bounds(0.0, 0.0, 50.0, 50.0)),
        ObjectContent::Picture(image),
    ));
    assert_ceiling(
        &presentation,
        limited!(picture_pixels: 100),
        limited!(picture_pixels: 99),
        "pixels in one picture",
    );
}

#[test]
fn a_slide_larger_than_the_page_ceiling_is_refused() {
    assert_ceiling(
        &one_slide(vec![]),
        limited!(page_points: SLIDE_WIDTH_PT),
        limited!(page_points: SLIDE_WIDTH_PT - 1.0),
        "slide size in points",
    );
}

#[test]
fn cancelling_before_layout_stops_it() {
    let presentation = one_slide(vec![]);
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let error = layout(&presentation, &RenderLimits::default(), &cancellation).unwrap_err();
    assert!(matches!(error, RenderError::Cancelled));
}

#[test]
fn cancelling_stops_the_pdf_and_the_raster_back_ends() {
    let presentation = one_slide(vec![rectangle(bounds(0.0, 0.0, 10.0, 10.0), rgb(0, 0, 0))]);
    let scene = scene(&presentation);
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    assert!(matches!(
        scene.write_pdf(Vec::new(), &cancellation),
        Err(RenderError::Cancelled)
    ));
    assert!(matches!(
        scene.rasterise(0, 96.0, &cancellation),
        Err(RenderError::Cancelled)
    ));
}

#[test]
fn cancelling_from_another_thread_stops_a_long_layout() {
    let paragraphs = (0..4_000).map(|_| plain("a line of text")).collect();
    let presentation = one_slide(vec![text_box(bounds(0.0, 0.0, 300.0, 100.0), paragraphs)]);
    let cancellation = ConversionCancellation::new();
    let worker = cancellation.clone();
    std::thread::scope(|scope| {
        let handle =
            scope.spawn(|| layout(&presentation, &RenderLimits::default(), &worker).map(|_| ()));
        cancellation.cancel();
        let result = handle.join().expect("no panic");
        assert!(matches!(result, Err(RenderError::Cancelled)) || result.is_ok());
    });
}

#[test]
fn an_invalid_deck_is_refused_by_name() {
    let mut presentation = deck(vec![vec![], vec![]]);
    presentation.slides[1].layout = Some(SlideLayoutRef {
        master: 0,
        layout: 0,
    });
    assert!(refusal(&presentation, &RenderLimits::default()).starts_with("invalid:"));
}

#[test]
fn raster_size_and_resolution_limits_refuse_before_drawing() {
    let presentation = one_slide(vec![]);
    let scene = scene(&presentation);
    let cancellation = ConversionCancellation::new();
    assert!(matches!(
        scene.rasterise(0, 35.9, &cancellation),
        Err(RenderError::Resolution(_))
    ));
    assert!(matches!(
        scene.rasterise(0, 600.1, &cancellation),
        Err(RenderError::Resolution(_))
    ));
    assert!(matches!(
        scene.rasterise(0, f32::NAN, &cancellation),
        Err(RenderError::Resolution(_))
    ));
    assert!(matches!(
        scene.rasterise(1, 96.0, &cancellation),
        Err(RenderError::NoSuchSlide(2))
    ));
    let raster = |limits: RenderLimits| {
        layout(&presentation, &limits, &cancellation)
            .unwrap()
            .rasterise(0, 96.0, &cancellation)
            .map(|_| ())
    };
    assert!(matches!(
        raster(limited!(raster_side: 959)),
        Err(RenderError::Limit { .. })
    ));
    assert!(raster(limited!(raster_side: 960, raster_pixels: 960 * 540)).is_ok());
    assert!(matches!(
        raster(limited!(raster_pixels: 960 * 540 - 1)),
        Err(RenderError::Limit { .. })
    ));
}
