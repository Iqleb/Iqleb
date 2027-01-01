use super::make_test_image;
use crate::common::options::options_for;
use crate::common::{convert_to, inspect};
use iqleb_core::{allowed_outputs, Family, InputFormat, OutputFormat};

const SMALL: [(OutputFormat, &str); 3] = [
    (OutputFormat::Tga, "tga"),
    (OutputFormat::Pnm, "pnm"),
    (OutputFormat::Qoi, "qoi"),
];

#[test]
fn every_raster_input_offers_the_three_small_formats() {
    for extension in [
        "png", "jpg", "bmp", "tiff", "webp", "gif", "tga", "pbm", "pgm", "ppm", "pnm", "pam", "qoi",
    ] {
        let input = InputFormat::from_extension(extension).unwrap();
        assert_eq!(input.family(), Family::Image, ".{extension}");
        for (output, _) in SMALL {
            assert!(allowed_outputs(input).contains(&output), ".{extension}");
        }
    }
    for upper in ["TGA", "PNM", "QOI"] {
        assert!(InputFormat::from_extension(upper).is_some());
    }
}

#[test]
fn pnm_extensions_all_name_the_pnm_input_and_output() {
    for extension in ["pbm", "pgm", "ppm", "pnm", "pam"] {
        assert_eq!(
            InputFormat::from_extension(extension),
            Some(InputFormat::Pnm)
        );
    }
    for extension in ["pgm", "ppm", "pnm", "pam"] {
        assert_eq!(
            OutputFormat::from_extension(extension),
            Some(OutputFormat::Pnm)
        );
    }
    assert_eq!(OutputFormat::from_extension("pbm"), None);
    assert_eq!(OutputFormat::Pnm.extension(), "pnm");
}

#[test]
fn a_picture_survives_every_small_format_and_back_to_png() {
    let dir = tempfile::tempdir().unwrap();
    let source = make_test_image(dir.path());
    let original = iqleb_image::decode_from_path(&source).unwrap().to_rgba8();
    for (format, extension) in SMALL {
        let made = convert_to(&source, format);
        assert_eq!(made.extension().unwrap(), extension);
        let info = inspect(&made);
        assert_eq!(info.family, Family::Image);
        let image = info.image.as_ref().unwrap();
        assert_eq!((image.width, image.height), (4, 4));
        let back = dir.path().join(format!("back-{extension}.png"));
        iqleb_core::convert(&made, &back, &options_for(OutputFormat::Png), |_| {}).unwrap();
        assert_eq!(
            iqleb_image::decode_from_path(&back).unwrap().to_rgba8(),
            original,
            "{extension}"
        );
    }
}

#[test]
fn the_small_formats_convert_between_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let source = make_test_image(dir.path());
    let original = iqleb_image::decode_from_path(&source).unwrap().to_rgba8();
    let tga = convert_to(&source, OutputFormat::Tga);
    let qoi = convert_to(&tga, OutputFormat::Qoi);
    let pnm = convert_to(&qoi, OutputFormat::Pnm);
    assert_eq!(
        iqleb_image::decode_from_path(&pnm).unwrap().to_rgba8(),
        original
    );
}
