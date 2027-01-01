use iqleb_core::slide_render::Op;

use super::support::{deck_with_slide, picture_xml, read_parts, scene_of, with_image};

const FRAME: (f32, f32, f32, f32) = (100.0, 50.0, 200.0, 150.0);

fn image_matrix(crop: &str) -> iqleb_core::slide_render::Matrix {
    let deck = with_image(deck_with_slide("", &picture_xml(10, FRAME, crop)));
    let presentation = read_parts(&deck);
    let scene = scene_of(&presentation);
    scene.pages[0]
        .ops
        .iter()
        .find_map(|op| match op {
            Op::Image(image) => Some(image.matrix),
            _ => None,
        })
        .expect("the picture is drawn")
}

#[test]
fn a_cropped_picture_is_magnified_so_only_the_kept_part_fits_the_frame() {
    let whole = image_matrix("");
    assert!((whole.a - 200.0).abs() < 0.01 && (whole.d - 150.0).abs() < 0.01);
    let cropped = image_matrix(r#"<a:srcRect l="25000" r="25000"/>"#);
    assert!((cropped.a - 400.0).abs() < 0.01, "{cropped:?}");
    assert!((cropped.d - 150.0).abs() < 0.01, "{cropped:?}");
    assert!((cropped.e - (100.0 - 100.0)).abs() < 0.01, "{cropped:?}");
}

#[test]
fn a_top_and_bottom_crop_moves_the_picture_up() {
    let whole = image_matrix("");
    let cropped = image_matrix(r#"<a:srcRect t="50000"/>"#);
    assert!((cropped.d - 300.0).abs() < 0.01, "{cropped:?}");
    assert!((cropped.f - (whole.f - 150.0)).abs() < 0.01, "{cropped:?}");
}
