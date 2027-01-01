use crate::common::options::options_for;
use crate::common::write_file;
use iqleb_core::{convert, image_thumbnail, inspect, OutputFormat};
use iqleb_image::{DecodedImage, EncodeFormat, ImageOptions};
use std::path::Path;

fn strip(width: u32, height: u32) -> Vec<u8> {
    let pixels = vec![0; width as usize * height as usize * 4];
    let image = DecodedImage::from_rgba8(width, height, pixels).unwrap();
    iqleb_image::encode_to_memory(EncodeFormat::Png, &image, ImageOptions::default()).unwrap()
}

fn convert_error(path: &Path) -> String {
    let options = options_for(OutputFormat::Bmp);
    convert(path, &path.with_extension("bmp"), &options, |_| {})
        .unwrap_err()
        .to_string()
}

#[test]
fn a_strip_past_the_axis_cap_names_the_rule_not_memory() {
    let dir = tempfile::tempdir().unwrap();
    for (name, width, height, expected) in [
        ("wide.png", 32_769, 1, "is 32,769 px wide"),
        ("tall.png", 1, 32_769, "is 32,769 px tall"),
    ] {
        let path = write_file(dir.path(), name, strip(width, height));
        let message = format!(
            "'{}' {expected}; Iqleb reads images at most 32,768 px wide and tall",
            path.display()
        );
        assert_eq!(convert_error(&path), message);
        assert_eq!(inspect(&path, None).unwrap_err().to_string(), message);
        assert_eq!(image_thumbnail(&path).unwrap_err().to_string(), message);
    }
}

#[test]
fn a_strip_at_the_axis_cap_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "edge.png", strip(32_768, 1));
    let output = dir.path().join("edge.bmp");
    let options = options_for(OutputFormat::Bmp);
    convert(&path, &output, &options, |_| {}).unwrap();
    assert!(output.is_file());
    assert!(inspect(&path, None).is_ok());
}
