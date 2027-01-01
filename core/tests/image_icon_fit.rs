use iqleb_core::{icon_fit, IconFit};

fn png(dir: &tempfile::TempDir, name: &str, width: u32, height: u32) -> std::path::PathBuf {
    let path = dir.path().join(name);
    image::RgbaImage::from_pixel(width, height, image::Rgba([1, 2, 3, 255]))
        .save(&path)
        .unwrap();
    path
}

#[test]
fn a_256_px_square_fits_both_icon_formats() {
    let dir = tempfile::tempdir().unwrap();
    let fit = icon_fit(&png(&dir, "a.png", 256, 256));

    assert_eq!(
        fit,
        Some(IconFit {
            width: 256,
            height: 256,
            ico: true,
            icns: true
        })
    );
}

#[test]
fn a_300_px_square_fits_neither() {
    let dir = tempfile::tempdir().unwrap();
    let fit = icon_fit(&png(&dir, "a.png", 300, 300)).unwrap();

    assert!(!fit.ico && !fit.icns);
}

#[test]
fn a_small_non_square_fits_ico_only() {
    let dir = tempfile::tempdir().unwrap();
    let fit = icon_fit(&png(&dir, "a.png", 48, 32)).unwrap();

    assert!(fit.ico && !fit.icns);
}

#[test]
fn a_512_px_square_fits_icns_only() {
    let dir = tempfile::tempdir().unwrap();
    let fit = icon_fit(&png(&dir, "a.png", 512, 512)).unwrap();

    assert!(!fit.ico && fit.icns);
}

#[test]
fn a_file_that_is_not_a_readable_picture_has_no_fit() {
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("a.csv");
    std::fs::write(&csv, "a\n1\n").unwrap();
    let broken = dir.path().join("b.png");
    std::fs::write(&broken, b"not a png").unwrap();

    assert_eq!(icon_fit(&csv), None);
    assert_eq!(icon_fit(&broken), None);
    assert_eq!(icon_fit(&dir.path().join("missing.png")), None);
}
