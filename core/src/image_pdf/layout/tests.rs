use super::*;

fn options(page_size: PdfPageSize, margin_mm: u32) -> PdfPageOptions {
    PdfPageOptions::new(page_size, margin_mm).unwrap()
}

fn dpi(value: f64) -> Resolution {
    Resolution { x: value, y: value }
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() < 1e-6
}

fn assert_rect(actual: Rect, expected: [f64; 4]) {
    let found = [actual.x, actual.y, actual.width, actual.height];
    assert!(
        found.iter().zip(expected).all(|(a, e)| close(*a, e)),
        "{found:?} != {expected:?}"
    );
}

#[test]
fn declared_resolution_is_trusted_only_inside_the_sane_range() {
    assert_eq!(trusted_dpi(Some(dpi(300.0))), dpi(300.0));
    let anisotropic = Resolution { x: 300.0, y: 150.0 };
    assert_eq!(trusted_dpi(Some(anisotropic)), anisotropic);
    for declared in [None, Some(dpi(1.0)), Some(dpi(20_000.0))] {
        assert_eq!(trusted_dpi(declared), dpi(FALLBACK_DPI));
    }
    let half = Resolution { x: 300.0, y: 5.0 };
    assert_eq!(trusted_dpi(Some(half)), dpi(FALLBACK_DPI));
}

#[test]
fn an_original_page_is_the_image_at_its_declared_resolution() {
    let placed = place((600, 300), dpi(300.0), options(PdfPageSize::Original, 0));
    assert!(close(placed.page.width, 144.0) && close(placed.page.height, 72.0));
    assert_rect(placed.image, [0.0, 0.0, 144.0, 72.0]);

    let placed = place(
        (96, 192),
        dpi(FALLBACK_DPI),
        options(PdfPageSize::Original, 0),
    );
    assert_rect(placed.image, [0.0, 0.0, 72.0, 144.0]);
}

#[test]
fn an_original_page_grows_by_the_margin_on_every_side() {
    let margin = 10.0 / MM_PER_INCH * POINTS_PER_INCH;
    let placed = place((72, 72), dpi(72.0), options(PdfPageSize::Original, 10));
    assert!(close(placed.page.width, 72.0 + 2.0 * margin));
    assert_rect(placed.image, [margin, margin, 72.0, 72.0]);
}

#[test]
fn an_original_page_shrinks_to_the_largest_page_a_reader_accepts() {
    let margin = 50.0 / MM_PER_INCH * POINTS_PER_INCH;
    let placed = place(
        (100_000, 50_000),
        dpi(10.0),
        options(PdfPageSize::Original, 50),
    );
    assert!(close(placed.page.width, MAX_PAGE_SIDE));
    let width = MAX_PAGE_SIDE - 2.0 * margin;
    assert_rect(placed.image, [margin, placed.image.y, width, width / 2.0]);
    assert!(close(placed.page.height, width / 2.0 + 2.0 * margin));
}

#[test]
fn an_original_page_never_falls_below_the_smallest_page_a_reader_accepts() {
    let placed = place((1, 1), dpi(10_000.0), options(PdfPageSize::Original, 0));
    assert!(close(placed.page.width, MIN_PAGE_SIDE) && close(placed.page.height, MIN_PAGE_SIDE));
    let side = 72.0 / 10_000.0;
    let offset = (MIN_PAGE_SIDE - side) / 2.0;
    assert_rect(placed.image, [offset, offset, side, side]);
}

#[test]
fn a_paper_page_turns_to_the_image_and_fits_it_centred() {
    let a4 = (595.275_590_551, 841.889_763_779);
    let tall = place((1000, 2000), dpi(72.0), options(PdfPageSize::A4, 0));
    assert!(close(tall.page.width, a4.0) && close(tall.page.height, a4.1));
    let width = a4.1 / 2.0;
    assert_rect(tall.image, [(a4.0 - width) / 2.0, 0.0, width, a4.1]);

    let wide = place((4000, 1000), dpi(300.0), options(PdfPageSize::Letter, 0));
    assert!(close(wide.page.width, 792.0) && close(wide.page.height, 612.0));
    assert_rect(wide.image, [0.0, (612.0 - 198.0) / 2.0, 792.0, 198.0]);

    let square = place((1000, 1000), dpi(72.0), options(PdfPageSize::Letter, 0));
    assert!(close(square.page.width, 612.0) && close(square.page.height, 792.0));
    assert_rect(square.image, [0.0, 90.0, 612.0, 612.0]);
}

#[test]
fn a_paper_page_never_enlarges_a_small_image() {
    let small = place((120, 120), dpi(FALLBACK_DPI), options(PdfPageSize::A4, 10));
    let a4 = (595.275_590_551, 841.889_763_779);
    assert_rect(
        small.image,
        [(a4.0 - 90.0) / 2.0, (a4.1 - 90.0) / 2.0, 90.0, 90.0],
    );
}

#[test]
fn a_paper_page_keeps_the_margin_clear() {
    let margin = 20.0 / MM_PER_INCH * POINTS_PER_INCH;
    let placed = place((1000, 1000), dpi(72.0), options(PdfPageSize::Letter, 20));
    let side = 612.0 - 2.0 * margin;
    assert_rect(placed.image, [margin, (792.0 - side) / 2.0, side, side]);
}

#[test]
fn unequal_resolutions_change_the_shape_on_the_page() {
    let placed = place(
        (300, 300),
        Resolution { x: 300.0, y: 150.0 },
        options(PdfPageSize::Original, 0),
    );
    assert_rect(placed.image, [0.0, 0.0, 72.0, 144.0]);
}

fn stored_corners() -> image::RgbImage {
    let mut stored = image::RgbImage::new(3, 2);
    stored.put_pixel(0, 0, image::Rgb([1, 0, 0]));
    stored.put_pixel(2, 0, image::Rgb([2, 0, 0]));
    stored.put_pixel(0, 1, image::Rgb([3, 0, 0]));
    stored.put_pixel(2, 1, image::Rgb([4, 0, 0]));
    stored
}

fn corner_of(image: &image::RgbImage, marker: u8) -> Corner {
    let (width, height) = image.dimensions();
    let (x, y, _) = image
        .enumerate_pixels()
        .find(|(_, _, pixel)| pixel.0[0] == marker)
        .unwrap();
    match (x == 0, y == 0) {
        (true, true) => Corner::TopLeft,
        (false, true) => {
            assert_eq!(x, width - 1);
            Corner::TopRight
        }
        (true, false) => {
            assert_eq!(y, height - 1);
            Corner::BottomLeft
        }
        (false, false) => Corner::BottomRight,
    }
}

#[test]
fn the_corner_table_matches_how_decoding_orients_pixels() {
    for orientation in 1..=8u8 {
        let mut shown = image::DynamicImage::ImageRgb8(stored_corners());
        shown.apply_orientation(image::metadata::Orientation::from_exif(orientation).unwrap());
        let shown = shown.to_rgb8();
        assert_eq!(shown.width() == 2, swaps_axes(orientation), "{orientation}");
        let found = [1, 2, 3, 4].map(|marker| corner_of(&shown, marker));
        assert_eq!(found, displayed_corners(orientation), "{orientation}");
    }
}

#[test]
fn the_image_matrix_sends_each_stored_corner_to_its_displayed_place() {
    let rect = Rect {
        x: 10.0,
        y: 20.0,
        width: 300.0,
        height: 200.0,
    };
    let unit = [(0.0, 1.0), (1.0, 1.0), (0.0, 0.0), (1.0, 0.0)];
    for orientation in 0..=9u8 {
        let [a, b, c, d, e, f] = image_matrix(rect, orientation);
        for ((u, v), corner) in unit.into_iter().zip(displayed_corners(orientation)) {
            let mapped = (a * u + c * v + e, b * u + d * v + f);
            assert_eq!(mapped, corner_point(rect, corner), "{orientation}");
        }
    }
    assert_eq!(image_matrix(rect, 1), [300.0, 0.0, 0.0, 200.0, 10.0, 20.0]);
}
