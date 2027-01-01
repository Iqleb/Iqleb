use std::path::Path;

use iqleb_image::{
    decode_frame, decode_from_path, frame_count, read_header_from_path, DecodedImage, EncodeFormat,
    ImageError, ImageOptions,
};

const KINDS: [(&str, EncodeFormat, &str); 6] = [
    ("PNG", EncodeFormat::Png, "png"),
    ("JPEG", EncodeFormat::Jpeg, "jpg"),
    ("BMP", EncodeFormat::Bmp, "bmp"),
    ("TIFF", EncodeFormat::Tiff, "tiff"),
    ("WebP", EncodeFormat::Webp, "webp"),
    ("GIF", EncodeFormat::Gif, "gif"),
];

fn encoded(format: EncodeFormat) -> Vec<u8> {
    let image = DecodedImage::from_rgba8(8, 8, vec![200; 8 * 8 * 4]).unwrap();
    iqleb_image::encode_to_memory(format, &image, ImageOptions::default()).unwrap()
}

fn refusals(path: &Path) -> Vec<ImageError> {
    vec![
        decode_from_path(path).unwrap_err(),
        read_header_from_path(path).unwrap_err(),
        frame_count(path).unwrap_err(),
        decode_frame(path, 0).unwrap_err(),
    ]
}

#[test]
fn every_entry_point_names_the_real_format_of_a_mismatched_extension() {
    let dir = tempfile::tempdir().unwrap();
    for (holds, format, extension) in KINDS {
        let bytes = encoded(format);
        for (named, _, named_extension) in KINDS {
            if named == holds {
                continue;
            }
            let path = dir.path().join(format!("{extension}.{named_extension}"));
            std::fs::write(&path, &bytes).unwrap();
            for error in refusals(&path) {
                assert_eq!(
                    error.to_string(),
                    format!(
                        "'{}' has the extension of {named} but holds {holds} data; rename it to .{extension}.",
                        path.display()
                    )
                );
            }
        }
    }
}

#[test]
fn a_truncated_header_of_another_format_still_names_that_format() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cut.jpg");
    std::fs::write(&path, &encoded(EncodeFormat::Png)[..12]).unwrap();
    for error in refusals(&path) {
        assert!(error.to_string().contains("holds PNG data"), "{error}");
    }
}

#[test]
fn files_without_an_image_signature_keep_the_decoder_refusal() {
    let dir = tempfile::tempdir().unwrap();
    for (index, content) in [
        &b""[..],
        b"x",
        b"abc",
        b"BM",
        b"RIFF\0\0\0\0WAVEfmt ",
        b"hello, this is not an image",
    ]
    .into_iter()
    .enumerate()
    {
        let path = dir.path().join(format!("{index}.jpg"));
        std::fs::write(&path, content).unwrap();
        for error in refusals(&path) {
            assert!(
                matches!(error, ImageError::InvalidImage { format: "JPEG", .. }),
                "{error}"
            );
        }
    }
}

#[test]
fn a_matching_signature_with_a_damaged_body_stays_an_invalid_image() {
    let dir = tempfile::tempdir().unwrap();
    for (label, format, extension) in KINDS {
        let path = dir.path().join(format!("cut.{extension}"));
        std::fs::write(&path, &encoded(format)[..20]).unwrap();
        let error = decode_from_path(&path).unwrap_err();
        assert!(
            matches!(&error, ImageError::InvalidImage { format, .. } if *format == label),
            "{error}"
        );
    }
}
