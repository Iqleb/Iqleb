use crate::common::options::options_for;
use crate::common::write_file;
use iqleb_core::{convert, image_thumbnail, inspect, OutputFormat};
use iqleb_image::{DecodedImage, EncodeFormat, ImageOptions};
use std::path::Path;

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

fn expected(path: &Path, named: &str, holds: &str, extension: &str) -> String {
    format!(
        "'{}' isn't valid — expected {named}: the file holds {holds} data; rename it to .{extension}",
        path.display()
    )
}

fn assert_every_entry_point_names(path: &Path, message: &str) {
    let options = options_for(OutputFormat::Png);
    let converted = convert(path, &path.with_extension("out.png"), &options, |_| {});
    assert_eq!(converted.unwrap_err().to_string(), message);
    assert_eq!(inspect(path, None).unwrap_err().to_string(), message);
    assert_eq!(image_thumbnail(path).unwrap_err().to_string(), message);
}

#[test]
fn every_image_under_another_images_extension_names_what_it_holds() {
    let dir = tempfile::tempdir().unwrap();
    for (holds, format, extension) in KINDS {
        let bytes = encoded(format);
        for (named, _, named_extension) in KINDS {
            if named == holds {
                continue;
            }
            let path = write_file(
                dir.path(),
                &format!("{extension}.{named_extension}"),
                &bytes,
            );
            assert_every_entry_point_names(&path, &expected(&path, named, holds, extension));
        }
    }
}

#[test]
fn the_extension_case_and_the_jpeg_spellings_do_not_hide_the_real_format() {
    let dir = tempfile::tempdir().unwrap();
    let webp = encoded(EncodeFormat::Webp);
    for name in ["photo.JPG", "photo.jpeg", "photo.jfif"] {
        let path = write_file(dir.path(), name, &webp);
        assert_every_entry_point_names(&path, &expected(&path, "JPEG", "WebP", "webp"));
    }
}

#[test]
fn a_file_with_no_image_signature_keeps_the_decoder_refusal() {
    let dir = tempfile::tempdir().unwrap();
    for (index, content) in [&b"x"[..], b"abc", b"hello, this is not an image"]
        .into_iter()
        .enumerate()
    {
        let path = write_file(dir.path(), &format!("{index}.jpg"), content);
        let message = inspect(&path, None).unwrap_err().to_string();
        assert!(
            message.starts_with(&format!(
                "'{}' isn't valid — expected JPEG: ",
                path.display()
            )),
            "{message}"
        );
        assert!(!message.contains("holds"), "{message}");
    }
}
