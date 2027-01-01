use super::support::*;
use super::*;

#[test]
fn the_dimension_cap_and_the_decode_reservation_still_guard_each_page() {
    let grey =
        |width, height| fixture::Page::new(width, height, vec![0], &[(258, &[8]), (262, &[1])]);
    let (_wide_dir, wide) = write_fixture(
        &fixture::build(&[grey(1, 1), grey(guard::MAX_IMAGE_DIMENSION + 1, 1)]).0,
        "wide.tiff",
    );
    let float = fixture::Page::new(
        7_000,
        7_000,
        vec![0],
        &[(258, &[32]), (262, &[1]), (339, &[3])],
    );
    let (_float_dir, float) = write_fixture(&fixture::build(&[float]).0, "float.tiff");

    assert!(decode_page(&wide, 0).is_ok());
    assert_eq!(page_count(&float).unwrap(), 1);
    for error in [
        page_count(&wide).unwrap_err(),
        decode_page(&wide, 1).unwrap_err(),
    ] {
        assert!(matches!(error, ImageError::AxisTooLarge { .. }), "{error}");
    }
    assert!(matches!(
        decode_page(&float, 0).unwrap_err(),
        ImageError::NeedsMemory {
            detail: crate::ImageMemoryDetail::DecoderLimits { .. },
            ..
        }
    ));
}

#[test]
fn pages_after_an_unparseable_first_page_count_and_decode() {
    let unknown = || fixture::Page::new(1, 1, vec![0], &[(258, &[8]), (262, &[32844])]);
    let grey = |level| fixture::Page::new(1, 1, vec![level], &[(258, &[8]), (262, &[1])]);
    let (_dir, path) = write_fixture(
        &fixture::build(&[unknown(), unknown(), grey(7), grey(9)]).0,
        "first.tiff",
    );
    assert_eq!(page_count(&path).unwrap(), 4);
    for index in 0..2 {
        assert!(matches!(
            decode_page(&path, index).unwrap_err(),
            ImageError::UnsupportedTiffPage { page, .. } if page == index + 1
        ));
    }
    for (index, level) in [(2, 7u8), (3, 9)] {
        assert_eq!(decode_page(&path, index).unwrap().to_rgba8().2[0], level);
    }
    assert!(matches!(
        decode_page(&path, 4).unwrap_err(),
        ImageError::FrameOutOfRange { count: 4, .. }
    ));
}

#[test]
fn a_lone_unparseable_page_is_refused_as_page_one() {
    let unknown = fixture::Page::new(1, 1, vec![0], &[(258, &[8]), (262, &[32844])]);
    let (_dir, path) = write_fixture(&fixture::build(&[unknown]).0, "lone.tiff");
    for error in [
        page_count(&path).unwrap_err(),
        decode_page(&path, 0).unwrap_err(),
    ] {
        assert!(
            matches!(error, ImageError::UnsupportedTiffPage { page: 1, .. }),
            "{error}"
        );
    }
}

#[test]
fn an_out_of_range_page_reports_the_exact_count() {
    let (_dir, path) = write_fixture(&fixture::multipage_tiff(), "scan.tiff");
    match decode_page(&path, 3).unwrap_err() {
        ImageError::FrameOutOfRange { index, count, .. } => {
            assert_eq!((index, count), (3, 3));
        }
        other => panic!("expected FrameOutOfRange, got {other}"),
    }
}

#[test]
fn memory_error_maps_unsupported_and_preserves_limits_and_decoding_errors() {
    use image::error::{
        DecodingError, LimitError, LimitErrorKind, UnsupportedError, UnsupportedErrorKind,
    };
    use image::{ExtendedColorType, ImageFormat};

    let variant_of = |colour, kind| {
        let error = image::ImageError::Unsupported(UnsupportedError::from_format_and_kind(
            ImageFormat::Tiff.into(),
            kind,
        ));
        match memory_error("<input>", "tiff", colour, error) {
            ImageError::UnsupportedTiffPage {
                path,
                page,
                variant,
            } => {
                assert_eq!(path, "<input>");
                assert_eq!(page, 1);
                variant
            }
            other => panic!("expected UnsupportedTiffPage, got {other:?}"),
        }
    };
    let unknown = || UnsupportedErrorKind::Color(ExtendedColorType::Unknown(24));
    assert_eq!(
        variant_of(Some(tiff::ColorType::YCbCr(8)), unknown()),
        "colour type YCbCr(8) is unsupported"
    );
    assert!(!variant_of(None, unknown()).is_empty());
    let fax = "compression method Fax3 is unsupported";
    assert_eq!(
        variant_of(
            Some(tiff::ColorType::Gray(1)),
            UnsupportedErrorKind::GenericFeature(fax.to_string())
        ),
        fax
    );

    let limits =
        image::ImageError::Limits(LimitError::from_kind(LimitErrorKind::InsufficientMemory));
    assert!(matches!(
        memory_error("<input>", "tiff", None, limits),
        ImageError::NeedsMemory {
            path,
            detail: crate::ImageMemoryDetail::DecoderLimits { .. },
        } if path == "<input>"
    ));

    let decoding =
        image::ImageError::Decoding(DecodingError::new(ImageFormat::Tiff.into(), "corrupt IFD"));
    assert!(matches!(
        memory_error("<input>", "tiff", Some(tiff::ColorType::YCbCr(8)), decoding),
        ImageError::InvalidImageData { format: "tiff", .. }
    ));

    let io_err = image::ImageError::IoError(io::Error::from(io::ErrorKind::UnexpectedEof));
    assert!(matches!(
        memory_error("<input>", "tiff", Some(tiff::ColorType::YCbCr(8)), io_err),
        ImageError::InvalidImageData { format: "tiff", .. }
    ));
}
