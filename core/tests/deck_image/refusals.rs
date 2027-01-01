use iqleb_core::OutputFormat;

use super::support::{convert, deck, huge_deck, options};

#[test]
fn a_resolution_outside_36_to_600_is_refused_before_any_output() {
    let dir = tempfile::tempdir().unwrap();
    for dpi in [0, 35, 601, 10_000] {
        let mut options = options(OutputFormat::Png, Some(0));
        options.slide_dpi = Some(dpi);
        let (output, result) = convert(&deck("small-slide"), dir.path(), &options);
        let message = result.unwrap_err().to_string();
        assert!(message.contains("36 to 600"), "{message}");
        assert!(!output.exists());
    }
}

#[test]
fn a_slide_over_the_pixel_ceiling_is_refused_naming_the_ceiling_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let (output, result) = convert(
        &huge_deck(),
        dir.path(),
        &options(OutputFormat::Png, Some(0)),
    );
    let message = result.unwrap_err().to_string();
    assert!(message.contains("16384"), "{message}");
    assert!(!output.exists());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn a_resolution_is_refused_for_input_that_is_not_a_deck() {
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("a.csv");
    std::fs::write(&csv, "a,b\n1,2\n").unwrap();
    let mut options = options(OutputFormat::Parquet, None);
    options.slide_dpi = Some(96);
    let (_, result) = convert(&csv, dir.path(), &options);
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("applies only to a presentation converted to images"));
}

#[test]
fn a_deck_converts_to_no_other_target() {
    let dir = tempfile::tempdir().unwrap();
    for to in [OutputFormat::Csv, OutputFormat::Docx, OutputFormat::Webp] {
        let (output, result) = convert(&deck("small-slide"), dir.path(), &options(to, None));
        assert!(result.is_err(), "{to:?}");
        assert!(!output.exists());
    }
}

#[test]
fn a_deck_that_is_not_a_package_is_refused_with_the_reader_code() {
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("fake.pptx");
    std::fs::write(&fake, b"not a zip archive").unwrap();
    let (output, result) = convert(&fake, dir.path(), &options(OutputFormat::Png, Some(0)));
    assert!(result.unwrap_err().to_string().contains("malformed"));
    assert!(!output.exists());
}

#[test]
fn a_macro_enabled_spelling_is_refused_by_name_before_any_work_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    for extension in ["pptm", "ppsm", "potm"] {
        let input = dir.path().join(format!("macro.{extension}"));
        std::fs::copy(deck("small-slide"), &input).unwrap();
        for to in [OutputFormat::Png, OutputFormat::Jpeg] {
            let output = dir.path().join(format!("out.{}", to.extension()));
            let error = iqleb_core::convert(&input, &output, &options(to, Some(0)), |_| {})
                .unwrap_err()
                .to_string();
            assert!(error.contains("active-content"), "{error}");
            assert!(error.contains(extension), "{error}");
            assert!(!output.exists());
        }
        let plan = iqleb_core::plan_deck_images(
            &input,
            None,
            &iqleb_core::ConversionCancellation::default(),
        );
        assert!(plan.unwrap_err().to_string().contains("active-content"));
    }
}
