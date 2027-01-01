use std::path::{Path, PathBuf};

use iqleb_image::{
    decode_svg_sized_cancellable, DecodedImage, ImageAxis, ImageError, ImageMemoryDetail, SvgSize,
};

const NS: &str = r#"xmlns="http://www.w3.org/2000/svg""#;

fn write(dir: &Path, svg: &str) -> PathBuf {
    let path = dir.join("picture.svg");
    std::fs::write(&path, svg).unwrap();
    path
}

fn draw(svg: &str, size: &str) -> Result<DecodedImage, ImageError> {
    let dir = tempfile::tempdir().unwrap();
    let size = SvgSize::parse(size).unwrap();
    decode_svg_sized_cancellable(&write(dir.path(), svg), Some(size), || false)
}

fn pixel(image: &DecodedImage, x: u32, y: u32) -> [u8; 4] {
    let (width, _, bytes) = image.to_rgba8();
    let at = ((y * width + x) * 4) as usize;
    bytes[at..at + 4].try_into().unwrap()
}

fn half_red(width: u32, height: u32) -> String {
    format!(
        r##"<svg {NS} width="{width}" height="{height}"><rect width="{}" height="{height}" fill="#ff0000"/></svg>"##,
        width / 2
    )
}

#[test]
fn a_scale_is_parsed_and_printed_back() {
    for (text, milli) in [
        ("2x", 2000),
        ("1.5x", 1500),
        ("0.125x", 125),
        ("64x", 64_000),
        (" 3X ", 3000),
    ] {
        assert_eq!(SvgSize::parse(text), Ok(SvgSize::Scale { milli }), "{text}");
    }
    assert_eq!(SvgSize::Scale { milli: 1500 }.to_string(), "1.5x");
    assert_eq!(SvgSize::Scale { milli: 2000 }.to_string(), "2x");
    assert_eq!(SvgSize::Width(800).to_string(), "800w");
    assert_eq!(SvgSize::Height(600).to_string(), "600h");
}

#[test]
fn a_width_or_height_is_parsed() {
    assert_eq!(SvgSize::parse("800w"), Ok(SvgSize::Width(800)));
    assert_eq!(SvgSize::parse("600H"), Ok(SvgSize::Height(600)));
    assert_eq!(SvgSize::parse("32768w"), Ok(SvgSize::Width(32_768)));
}

#[test]
fn sizes_outside_the_documented_ranges_or_shapes_are_refused() {
    for text in [
        "", "x", "2", "0x", "0.124x", "64.001x", "65x", "1.2345x", "-2x", "+2x", "1e1x", "2 x",
        ".5x", "0w", "32769w", "0h", "1.5w", "w", "800px", "two", "2xx", "８x", "2ｘ", "é",
    ] {
        let error = SvgSize::parse(text).unwrap_err();
        assert!(error.contains(&format!("got '{text}'")), "{text}: {error}");
    }
}

#[test]
fn two_times_draws_at_twice_the_size_with_crisp_edges_and_records_192_dpi() {
    let image = draw(&half_red(10, 10), "2x").unwrap();
    assert_eq!((image.width(), image.height()), (20, 20));
    assert_eq!(pixel(&image, 9, 10), [255, 0, 0, 255]);
    assert_eq!(pixel(&image, 10, 10), [0, 0, 0, 0]);
    let resolution = image.resolution().unwrap();
    assert_eq!((resolution.x, resolution.y), (192.0, 192.0));
}

#[test]
fn the_renderer_draws_at_the_new_scale_instead_of_resampling() {
    let svg = format!(
        r##"<svg {NS} width="4" height="4"><circle cx="2" cy="2" r="1.5" fill="none" stroke="#000000" stroke-width="0.25"/></svg>"##
    );
    let scaled = draw(&svg, "8x").unwrap();
    let (width, _, bytes) = scaled.to_rgba8();
    let distinct: std::collections::BTreeSet<u8> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|rgba| rgba[3])
        .collect();
    assert_eq!(width, 32);
    assert!(distinct.len() > 4, "{} alpha levels", distinct.len());
    assert_eq!(pixel(&scaled, 16, 16), [0, 0, 0, 0]);
}

#[test]
fn the_size_rounds_up_like_an_unscaled_picture() {
    let image = draw(&half_red(11, 3), "1.5x").unwrap();
    assert_eq!((image.width(), image.height()), (17, 5));
    let image = draw(&half_red(120, 100), "0.125x").unwrap();
    assert_eq!((image.width(), image.height()), (15, 13));
}

#[test]
fn a_target_width_or_height_keeps_the_aspect_ratio_and_the_dpi_follows_the_scale() {
    let svg = half_red(120, 100);
    let image = draw(&svg, "240w").unwrap();
    assert_eq!((image.width(), image.height()), (240, 200));
    assert_eq!(image.resolution().unwrap().x, 192.0);
    let image = draw(&svg, "50h").unwrap();
    assert_eq!((image.width(), image.height()), (60, 50));
    assert_eq!(image.resolution().unwrap().x, 48.0);
    let image = draw(&svg, "50w").unwrap();
    assert_eq!((image.width(), image.height()), (50, 42));
}

#[test]
fn the_view_box_is_scaled_with_the_drawing() {
    let svg = format!(
        r##"<svg {NS} width="20" height="20" viewBox="0 0 10 10"><rect x="5" width="5" height="10" fill="#00ff00"/></svg>"##
    );
    let image = draw(&svg, "2x").unwrap();
    assert_eq!((image.width(), image.height()), (40, 40));
    assert_eq!(pixel(&image, 19, 20), [0, 0, 0, 0]);
    assert_eq!(pixel(&image, 20, 20), [0, 255, 0, 255]);
}

#[test]
fn the_same_file_and_size_give_the_same_pixels() {
    let svg = format!(
        r##"<svg {NS} width="30" height="20"><defs><radialGradient id="g"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#306"/></radialGradient></defs><rect width="30" height="20" fill="url(#g)"/></svg>"##
    );
    let first = draw(&svg, "3x").unwrap().to_rgba8();
    assert_eq!(first, draw(&svg, "3x").unwrap().to_rgba8());
}

#[test]
fn no_size_is_the_unscaled_picture_at_96_dpi() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), &half_red(10, 10));
    let image = decode_svg_sized_cancellable(&path, None, || false).unwrap();
    assert_eq!((image.width(), image.height()), (10, 10));
    assert_eq!(image.resolution().unwrap().x, 96.0);
}

#[test]
fn a_drawing_larger_than_the_side_limit_is_refused_before_it_is_allocated() {
    let error = draw(&half_red(1000, 10), "64x").unwrap_err();
    assert!(
        matches!(
            error,
            ImageError::AxisTooLarge {
                axis: ImageAxis::Wide,
                size: 64_000,
                ..
            }
        ),
        "{error:?}"
    );
    let error = draw(&half_red(10, 1000), "64x").unwrap_err();
    assert!(
        matches!(
            error,
            ImageError::AxisTooLarge {
                axis: ImageAxis::Tall,
                size: 64_000,
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn a_scaled_size_over_the_memory_limit_needs_more_memory() {
    let error = draw(&half_red(8192, 8192), "4x").unwrap_err();
    assert!(
        matches!(
            error,
            ImageError::NeedsMemory {
                detail: ImageMemoryDetail::HeaderTooBig {
                    width: 32_768,
                    height: 32_768,
                    ..
                },
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn a_scale_below_the_limit_that_a_target_size_implies_is_refused() {
    let error = draw(&half_red(1000, 1000), "10w").unwrap_err();
    match error {
        ImageError::UnsupportedSvg { reason, .. } => {
            assert!(
                reason.contains("0.010x") && reason.contains("0.125x to 64x"),
                "{reason}"
            )
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_drawing_too_large_at_its_own_size_is_drawn_when_the_scaled_size_fits() {
    let svg = half_red(40_000, 40_000);
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), &svg);
    assert!(matches!(
        decode_svg_sized_cancellable(&path, None, || false),
        Err(ImageError::AxisTooLarge { .. })
    ));
    let image = draw(&svg, "5000w").unwrap();
    assert_eq!((image.width(), image.height()), (5000, 5000));
}

#[test]
fn the_work_estimate_follows_the_scaled_size() {
    let svg = format!(
        r##"<svg {NS} width="400" height="400"><defs><filter id="f" x="0" y="0" width="1" height="1"><feMorphology operator="dilate" radius="50"/></filter></defs><rect width="400" height="400" fill="#000" filter="url(#f)"/></svg>"##
    );
    assert!(draw(&svg, "1x").is_ok());
    let error = draw(&svg, "8x").unwrap_err();
    match error {
        ImageError::UnsupportedSvg { reason, .. } => {
            assert!(reason.contains("an estimated"), "{reason}")
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_cancelled_scaled_render_returns_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), &half_red(10, 10));
    let error = decode_svg_sized_cancellable(&path, Some(SvgSize::Scale { milli: 2000 }), || true)
        .unwrap_err();
    assert!(matches!(error, ImageError::DecodeCancelled), "{error:?}");
}
