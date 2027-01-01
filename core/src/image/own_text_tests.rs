use super::map_error;
use crate::IqlebError;
use iqleb_image::ImageError;
use std::path::Path;

fn tag_of(error: ImageError) -> (String, String) {
    let mapped = map_error(Path::new("a.psd"), Path::new("a.png"), error);
    let tag = mapped
        .fields()
        .into_iter()
        .find(|(key, _)| *key == "detailTag")
        .map(|(_, value)| value)
        .unwrap();
    (tag, mapped.to_string())
}

#[test]
fn a_photoshop_read_failure_is_image_refused_with_its_wrapper_sentence() {
    let (tag, text) = tag_of(ImageError::InvalidPsdRead {
        path: "a.psd".into(),
        reason: "its image data could not be read: Input/output error (os error 5)".into(),
    });
    assert_eq!(tag, "image-refused");
    assert!(text.contains("its image data could not be read"), "{text}");
}

#[test]
fn an_svg_renderer_that_cannot_start_is_image_refused_and_a_parser_message_stays_foreign() {
    let (tag, _) = tag_of(ImageError::InvalidSvg {
        path: "a.svg".into(),
        reason: "the renderer could not start: Resource temporarily unavailable (os error 11)"
            .into(),
    });
    assert_eq!(tag, "image-refused");
    let (tag, _) = tag_of(ImageError::InvalidSvgParse {
        path: "a.svg".into(),
        reason: "unexpected end of stream".into(),
    });
    assert_eq!(tag, "foreign");
}

#[test]
fn a_plain_io_error_in_an_image_read_stays_foreign() {
    let error = ImageError::InvalidImage {
        path: "a.tif".into(),
        format: "TIFF",
        source: image::ImageError::IoError(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "lossless JPEG components do not match the TIFF samples",
        )),
    };
    let mapped = map_error(Path::new("a.tif"), Path::new("a.png"), error);
    let IqlebError::InvalidData { detail, .. } = &mapped else {
        panic!("{mapped:?}");
    };
    assert_eq!(detail.tag(), Some("foreign"));
}
