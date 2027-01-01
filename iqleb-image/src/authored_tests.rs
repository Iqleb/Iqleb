use super::*;
use crate::own_io;
use image::ImageFormat;

#[test]
fn a_sentence_iqleb_wrote_is_kept_and_a_decoder_sentence_is_not() {
    let own = authored(ImageFormat::Bmp, "the pixel data starts at byte 10");
    assert_eq!(
        damaged_text("BMP", &own),
        "the pixel data starts at byte 10"
    );
    let library = image::ImageError::Decoding(image::error::DecodingError::new(
        ImageFormat::Bmp.into(),
        "the pixel data starts at byte 10",
    ));
    assert_eq!(damaged_text("BMP", &library), "the BMP data is damaged");
}

#[test]
fn an_io_sentence_iqleb_wrote_is_found_and_an_operating_system_or_plain_io_error_is_not() {
    let own = image::ImageError::IoError(own_io(
        std::io::ErrorKind::InvalidData,
        "lossless JPEG components do not match the TIFF samples",
    ));
    assert_eq!(
        crate::own_io_text(&own).as_deref(),
        Some("lossless JPEG components do not match the TIFF samples")
    );
    for foreign in [
        std::io::Error::from_raw_os_error(5),
        std::io::Error::new(std::io::ErrorKind::InvalidData, "a library message"),
    ] {
        assert_eq!(
            crate::own_io_text(&image::ImageError::IoError(foreign)),
            None
        );
    }
}
