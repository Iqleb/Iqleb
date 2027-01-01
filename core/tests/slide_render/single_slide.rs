use iqleb_core::rich_content::read_pptx;
use iqleb_core::slide_render::{layout, layout_slide, RenderError, RenderLimits};
use iqleb_core::ConversionCancellation;

fn deck_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("deck-render")
        .join("decks")
        .join(format!("{name}.pptx"))
}

fn presentation(name: &str) -> iqleb_core::rich_content::Presentation {
    read_pptx(&deck_path(name)).expect("reads").presentation
}

#[test]
fn one_slide_is_laid_out_exactly_as_in_the_whole_deck() {
    let presentation = presentation("multi-slide");
    let limits = RenderLimits::default();
    let cancellation = ConversionCancellation::new();
    let whole = layout(&presentation, &limits, &cancellation).unwrap();
    assert!(whole.pages.len() > 1);
    for (index, page) in whole.pages.iter().enumerate() {
        let single = layout_slide(&presentation, index, &limits, &cancellation).unwrap();
        assert_eq!(single.pages.len(), 1);
        assert_eq!(&single.pages[0], page);
        assert_eq!(
            single.rasterise(0, 96.0, &cancellation).unwrap(),
            whole.rasterise(index, 96.0, &cancellation).unwrap()
        );
    }
}

#[test]
fn the_report_of_one_slide_keeps_the_slide_number_of_the_deck() {
    let presentation = presentation("hidden-slide");
    let whole = layout(
        &presentation,
        &RenderLimits::default(),
        &ConversionCancellation::new(),
    )
    .unwrap();
    let hidden = whole.report.hidden_slides[0];
    let single = layout_slide(
        &presentation,
        hidden - 1,
        &RenderLimits::default(),
        &ConversionCancellation::new(),
    )
    .unwrap();
    assert_eq!(single.report.hidden_slides, [hidden]);
}

#[test]
fn a_slide_past_the_end_is_refused() {
    let presentation = presentation("multi-slide");
    let error = layout_slide(
        &presentation,
        presentation.slides.len(),
        &RenderLimits::default(),
        &ConversionCancellation::new(),
    )
    .unwrap_err();
    assert!(
        matches!(error, RenderError::NoSuchSlide(number) if number == presentation.slides.len() + 1)
    );
}

#[test]
fn the_raster_size_names_the_ceiling_without_drawing() {
    let presentation = presentation("small-slide");
    let scene = layout(
        &presentation,
        &RenderLimits {
            raster_side: 100,
            ..RenderLimits::default()
        },
        &ConversionCancellation::new(),
    )
    .unwrap();
    assert!(matches!(
        scene.raster_size(0, 96.0),
        Err(RenderError::Limit { limit: 100, .. })
    ));
    assert_eq!(
        layout(
            &presentation,
            &RenderLimits::default(),
            &ConversionCancellation::new()
        )
        .unwrap()
        .raster_size(0, 96.0)
        .unwrap(),
        (960, 540)
    );
}
