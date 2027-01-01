use image::error::{DecodingError, ImageFormatHint};
use image::{ImageError, ImageFormat};
use iqleb_image::damaged_text;
use std::io::ErrorKind;

const TRUNCATED: &str = "the file is truncated or empty";

#[derive(Debug)]
struct Library(&'static str);

impl std::fmt::Display for Library {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for Library {}

fn decoding(format: ImageFormat, text: &str) -> ImageError {
    ImageError::Decoding(DecodingError::new(
        ImageFormatHint::Exact(format),
        text.to_string(),
    ))
}

fn from_library(format: ImageFormat, text: &'static str) -> ImageError {
    ImageError::Decoding(DecodingError::new(
        ImageFormatHint::Exact(format),
        Library(text),
    ))
}

#[test]
fn decoder_text_never_reaches_the_sentence() {
    for (format, name, text) in [
        (
            ImageFormat::Png,
            "PNG",
            "Corrupt deflate stream. DistanceTooFarBack",
        ),
        (
            ImageFormat::Jpeg,
            "JPEG",
            "Error decoding huffman values: Bad Huffman Table",
        ),
        (ImageFormat::Gif, "GIF", "invalid code in LZW stream"),
        (ImageFormat::WebP, "WebP", "Corrupt bitstream"),
    ] {
        assert_eq!(
            damaged_text(name, &from_library(format, text)),
            format!("the {name} data is damaged")
        );
    }
}

#[test]
fn a_cut_file_is_named_whether_the_stream_or_iqleb_found_it() {
    let early = ImageError::IoError(ErrorKind::UnexpectedEof.into());
    assert_eq!(damaged_text("PNG", &early), TRUNCATED);
    let found = decoding(
        ImageFormat::Jpeg,
        "file is truncated: missing end-of-image marker",
    );
    assert_eq!(damaged_text("JPEG", &found), TRUNCATED);
}
