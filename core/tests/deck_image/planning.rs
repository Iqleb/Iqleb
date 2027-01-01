use iqleb_core::{
    check_deck_fanout_bytes, check_fanout_layouts, plan_deck_images, ConversionCancellation,
    OutputFormat,
};

use super::support::{deck, huge_deck};

#[test]
fn the_plan_counts_every_slide_including_hidden_ones_with_its_pixel_size() {
    let plan =
        plan_deck_images(&deck("hidden-slide"), None, &ConversionCancellation::new()).unwrap();
    assert!(plan.slides >= 2);
    assert_eq!(plan.layouts.len(), plan.slides);
    assert!(plan
        .layouts
        .iter()
        .all(|layout| layout.width > 0 && layout.height > 0));
}

#[test]
fn the_plan_follows_the_resolution() {
    let cancellation = ConversionCancellation::new();
    let base = plan_deck_images(&deck("small-slide"), Some(96), &cancellation).unwrap();
    let double = plan_deck_images(&deck("small-slide"), Some(192), &cancellation).unwrap();
    assert_eq!(double.layouts[0].width, base.layouts[0].width * 2);
    assert_eq!(double.layouts[0].height, base.layouts[0].height * 2);
}

#[test]
fn the_plan_refuses_a_slide_over_the_ceiling_before_any_file_exists() {
    let error = plan_deck_images(&huge_deck(), None, &ConversionCancellation::new()).unwrap_err();
    assert!(error.to_string().contains("16384"), "{error}");
}

#[test]
fn the_plan_refuses_a_resolution_outside_the_range() {
    let error = plan_deck_images(
        &deck("small-slide"),
        Some(601),
        &ConversionCancellation::new(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("36 to 600"), "{error}");
}

#[test]
fn the_total_output_ceiling_judges_the_whole_deck() {
    let plan =
        plan_deck_images(&deck("multi-slide"), None, &ConversionCancellation::new()).unwrap();
    assert!(check_deck_fanout_bytes(&plan, OutputFormat::Png).is_ok());
    let refusal = check_fanout_layouts(&plan.layouts, OutputFormat::Png, 1).unwrap_err();
    let one = u64::from(plan.layouts[0].width) * u64::from(plan.layouts[0].height) * 3;
    assert!(refusal.bytes >= one * plan.slides as u64);
}
