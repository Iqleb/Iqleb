use super::support::*;
use super::*;

#[test]
fn every_tiff_page_counts_and_decodes_with_its_own_orientation() {
    let (_dir, path) = write_fixture(&fixture::multipage_tiff(), "scan.tiff");
    assert_eq!(page_count(&path).unwrap(), 3);

    for index in 0..3 {
        let decoded = decode_page(&path, index).unwrap();
        assert_eq!(decoded.to_rgba8(), fixture::expected_page(index));
    }
    assert_eq!(
        decode_page(&path, 0).unwrap().to_rgba8(),
        crate::decode_from_path(&path).unwrap().to_rgba8(),
        "page zero must keep the ordinary TIFF decoder's behavior"
    );
}

#[test]
fn counting_and_reaching_a_page_open_the_file_a_constant_number_of_times() {
    let grey = |level| fixture::Page::new(1, 1, vec![level], &[(258, &[8]), (262, &[1])]);
    let pages: Vec<_> = (0..2000).map(|page| grey(page as u8)).collect();
    let (_dir, path) = write_fixture(&fixture::build(&pages).0, "long.tiff");
    OPENED_FILES.set(0);
    FILE_READS.set(0);
    assert_eq!(page_count(&path).unwrap(), 2000);
    assert_eq!(OPENED_FILES.get(), 1);
    assert!(FILE_READS.get() < 100, "{}", FILE_READS.get());
    OPENED_FILES.set(0);
    DECODED_PAGES.set(0);
    let last = decode_page(&path, 1999).unwrap();
    assert_eq!(last.to_rgba8(), (1, 1, vec![207, 207, 207, 255]));
    assert_eq!(OPENED_FILES.get(), 2);
    assert_eq!(DECODED_PAGES.get(), 1);
    assert!(matches!(
        decode_page(&path, 2000),
        Err(ImageError::FrameOutOfRange { count: 2000, .. })
    ));
}

#[test]
fn reaching_a_page_validates_every_page_before_it() {
    let grey =
        |width, height| fixture::Page::new(width, height, vec![0], &[(258, &[8]), (262, &[1])]);
    let wide = guard::MAX_IMAGE_DIMENSION + 1;
    let (_dir, path) = write_fixture(
        &fixture::build(&[grey(1, 1), grey(wide, 1), grey(1, 1)]).0,
        "wide-middle.tiff",
    );
    assert!(decode_page(&path, 0).is_ok());
    for error in [
        page_count(&path).unwrap_err(),
        decode_page(&path, 1).unwrap_err(),
        decode_page(&path, 2).unwrap_err(),
        decode_page(&path, 3).unwrap_err(),
    ] {
        assert!(matches!(error, ImageError::AxisTooLarge { .. }), "{error}");
    }
}

#[test]
fn a_malformed_later_directory_is_one_damaged_page_and_a_bad_pointer_ends_the_chain() {
    for (name, bytes, pages) in [
        ("truncated.tiff", fixture::truncated_later_ifd_tiff(), 2),
        ("cycle.tiff", fixture::cyclic_ifd_tiff(), 2),
        ("outside.tiff", fixture::out_of_file_ifd_tiff(), 1),
    ] {
        let (_dir, path) = write_fixture(&bytes, name);
        assert_eq!(page_count(&path).unwrap(), pages, "{name}");
    }
}

#[test]
fn every_page_is_covered_by_the_dimension_guard() {
    let (_dir, path) = write_fixture(&fixture::oversized_later_page_tiff(), "oversized-page.tiff");
    for error in [
        page_count(&path).unwrap_err(),
        decode_page(&path, 1).unwrap_err(),
    ] {
        assert!(matches!(error, ImageError::NeedsMemory { .. }), "{error}");
    }
}

#[test]
fn every_variant_page_counts_and_decodes_or_is_refused_on_its_own() {
    let (_dir, path) = write_fixture(&fixture::variant_pages(), "variants.tiff");
    assert_eq!(page_count(&path).unwrap(), fixture::VARIANT_PAGES);

    for index in 0..fixture::VARIANT_PAGES {
        let (_single_dir, single) = write_fixture(&fixture::variant_page(index), "variant.tiff");
        for (page, decoded) in [
            (index + 1, decode_page(&path, index)),
            (1, decode_page(&single, 0)),
            (1, crate::decode_from_path(&single)),
        ] {
            match (decoded, fixture::expected_variant(index)) {
                (Ok(image), Ok(expected)) => {
                    assert_eq!(image.to_rgba8(), expected, "variant {index}")
                }
                (
                    Err(ImageError::UnsupportedTiffPage {
                        page: refused,
                        variant,
                        ..
                    }),
                    Err(named),
                ) => assert_eq!((refused, variant.as_str()), (page, named)),
                (decoded, expected) => panic!(
                    "variant {index}: decoded {:?}, expected {expected:?}",
                    decoded
                        .map(|image| image.to_rgba8())
                        .map_err(|e| e.to_string())
                ),
            }
        }
    }
}
