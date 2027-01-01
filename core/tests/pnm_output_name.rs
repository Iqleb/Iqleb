use image::{DynamicImage, ImageBuffer};
use iqleb_core::{default_output_path, OutputFormat};
use iqleb_image::{encode_to_memory, DecodedImage, EncodeFormat, ImageOptions};
use std::path::Path;

fn layouts() -> Vec<(DynamicImage, &'static str, &'static [u8])> {
    let eight = |channels: usize| vec![7u8; 4 * 3 * channels];
    let sixteen = |channels: usize| vec![900u16; 4 * 3 * channels];
    vec![
        (
            DynamicImage::ImageLuma8(ImageBuffer::from_raw(4, 3, eight(1)).unwrap()),
            "pgm",
            b"P5",
        ),
        (
            DynamicImage::ImageLumaA8(ImageBuffer::from_raw(4, 3, eight(2)).unwrap()),
            "pam",
            b"P7",
        ),
        (
            DynamicImage::ImageRgb8(ImageBuffer::from_raw(4, 3, eight(3)).unwrap()),
            "ppm",
            b"P6",
        ),
        (
            DynamicImage::ImageRgba8(ImageBuffer::from_raw(4, 3, eight(4)).unwrap()),
            "pam",
            b"P7",
        ),
        (
            DynamicImage::ImageLuma16(ImageBuffer::from_raw(4, 3, sixteen(1)).unwrap()),
            "pgm",
            b"P5",
        ),
        (
            DynamicImage::ImageLumaA16(ImageBuffer::from_raw(4, 3, sixteen(2)).unwrap()),
            "pam",
            b"P7",
        ),
        (
            DynamicImage::ImageRgb16(ImageBuffer::from_raw(4, 3, sixteen(3)).unwrap()),
            "ppm",
            b"P6",
        ),
        (
            DynamicImage::ImageRgba16(ImageBuffer::from_raw(4, 3, sixteen(4)).unwrap()),
            "pam",
            b"P7",
        ),
    ]
}

#[test]
fn default_name_follows_the_variant_the_output_holds() {
    let dir = tempfile::tempdir().unwrap();
    for (image, extension, magic) in layouts() {
        let decoded = DecodedImage::from_dynamic(image.clone());
        let source = dir.path().join("photo.png");
        let png = encode_to_memory(EncodeFormat::Png, &decoded, ImageOptions::default()).unwrap();
        std::fs::write(&source, png).unwrap();
        let named = default_output_path(&source, OutputFormat::Pnm);
        assert_eq!(
            named,
            dir.path().join(format!("photo.{extension}")),
            "{:?}",
            image.color()
        );
        let pnm = encode_to_memory(EncodeFormat::Pnm, &decoded, ImageOptions::default()).unwrap();
        assert!(pnm.starts_with(magic), "{:?}", image.color());
    }
}

#[test]
fn unreadable_or_missing_input_keeps_the_pnm_name() {
    let dir = tempfile::tempdir().unwrap();
    let broken = dir.path().join("broken.png");
    std::fs::write(&broken, b"not a picture").unwrap();
    assert_eq!(
        default_output_path(&broken, OutputFormat::Pnm),
        dir.path().join("broken.pnm")
    );
    assert_eq!(
        default_output_path(Path::new("missing.png"), OutputFormat::Pnm),
        Path::new("missing.pnm")
    );
}

#[test]
fn other_targets_keep_their_names() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("photo.png");
    let decoded = DecodedImage::from_dynamic(layouts().remove(0).0);
    std::fs::write(
        &source,
        encode_to_memory(EncodeFormat::Png, &decoded, ImageOptions::default()).unwrap(),
    )
    .unwrap();
    assert_eq!(
        default_output_path(&source, OutputFormat::Tga),
        dir.path().join("photo.tga")
    );
}
