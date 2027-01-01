use super::map_error;
use crate::IqlebError;
use iqleb_image::ImageError;
use std::path::Path;

fn refused(source: image::ImageError) -> IqlebError {
    map_error(
        Path::new("a.png"),
        Path::new("a.bmp"),
        ImageError::InvalidImage {
            path: "a.png".into(),
            format: "PNG",
            source,
        },
    )
}

#[test]
fn an_operating_system_read_error_keeps_its_text_and_stays_foreign() {
    let error = refused(image::ImageError::IoError(
        std::io::Error::from_raw_os_error(5),
    ));
    let IqlebError::InvalidData { detail, .. } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(detail.tag(), Some("foreign"));
    assert!(
        error
            .to_string()
            .contains(&std::io::Error::from_raw_os_error(5).to_string()),
        "{error}"
    );
    assert!(!error.to_string().contains("is damaged"), "{error}");
}

#[test]
fn a_decoder_complaint_is_damage_and_a_cut_file_is_truncation() {
    let decoding = refused(image::ImageError::Decoding(
        image::error::DecodingError::new(image::ImageFormat::Png.into(), "Corrupt deflate stream"),
    ));
    assert!(decoding.to_string().ends_with("the PNG data is damaged"));
    let cut = refused(image::ImageError::IoError(
        std::io::ErrorKind::UnexpectedEof.into(),
    ));
    assert!(cut.to_string().ends_with("the file is truncated or empty"));
}
