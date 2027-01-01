use super::completed;
use image::{DynamicImage, ImageFormat};

#[test]
fn a_png_cut_inside_iend_completes_to_exactly_its_iend() {
    let mut whole = std::io::Cursor::new(Vec::new());
    DynamicImage::new_rgb8(2, 2)
        .write_to(&mut whole, ImageFormat::Png)
        .unwrap();
    let whole = whole.into_inner();
    for kept in [0, 4, 8, 11] {
        let cut = &whole[..whole.len() - 12 + kept];
        assert_eq!(completed(cut, ImageFormat::Png).unwrap(), whole);
    }
    assert_eq!(completed(&whole, ImageFormat::Png), None);
}
