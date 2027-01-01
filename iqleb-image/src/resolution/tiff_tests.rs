use tiff::encoder::{colortype, Rational, TiffEncoder};
use tiff::tags::ResolutionUnit;

use super::*;

#[test]
fn each_tiff_page_reports_its_own_resolution_and_unit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scan.tif");
    let mut encoder = TiffEncoder::new(File::create(&path).unwrap()).unwrap();
    for (unit, n) in [
        (ResolutionUnit::Inch, 300),
        (ResolutionUnit::Centimeter, 100),
        (ResolutionUnit::None, 72),
    ] {
        let mut page = encoder.new_image::<colortype::Gray8>(2, 2).unwrap();
        page.resolution(unit, Rational { n, d: 1 });
        page.write_data(&[0, 1, 2, 3]).unwrap();
    }
    let close = |found: Option<Resolution>, dpi: f64| {
        let found = found.unwrap();
        assert!(
            (found.x - dpi).abs() < 1e-9 && (found.y - dpi).abs() < 1e-9,
            "{found:?}"
        );
    };
    close(read_resolution(&path, 0), 300.0);
    close(read_resolution(&path, 1), 254.0);
    assert_eq!(read_resolution(&path, 2), None);
    assert_eq!(read_resolution(&path, 3), None);
}
