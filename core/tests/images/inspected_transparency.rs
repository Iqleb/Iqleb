use std::path::Path;

use iqleb_core::{inspect, SheetSelector};
use serde_json::{json, Value};

use super::{animation_fixtures, tiff_fixtures};
use crate::common::write_file;

fn transparent(path: &Path, sheet: Option<SheetSelector>) -> Option<Value> {
    let image = inspect(path, sheet.as_ref()).unwrap().image;
    let image = serde_json::to_value(image).unwrap();
    image.get("transparent").cloned()
}

#[test]
fn a_still_picture_says_whether_any_pixel_is_transparent() {
    let dir = tempfile::tempdir().unwrap();
    for (name, last, expected) in [
        ("opaque.png", 255, false),
        ("clear.png", 0, true),
        ("faint.png", 254, true),
        ("opaque.webp", 255, false),
        ("clear.webp", 0, true),
        ("clear.tiff", 0, true),
    ] {
        let path = dir.path().join(name);
        image::RgbaImage::from_fn(8, 8, |x, y| {
            image::Rgba([20, 40, 60, if (x, y) == (7, 7) { last } else { 255 }])
        })
        .save(&path)
        .unwrap();
        assert_eq!(transparent(&path, None), Some(json!(expected)), "{name}");
    }
    let photo = dir.path().join("photo.jpg");
    image::RgbImage::new(8, 8).save(&photo).unwrap();
    assert_eq!(transparent(&photo, None), Some(json!(false)));
}

#[test]
fn several_opaque_frames_stay_unknown_and_a_transparent_one_is_certain() {
    let dir = tempfile::tempdir().unwrap();
    let opaque = write_file(dir.path(), "opaque.png", animation_fixtures::apng());
    assert_eq!(transparent(&opaque, None), Some(Value::Null));
    let pages = write_file(dir.path(), "scan.tiff", tiff_fixtures::multipage_tiff());
    for page in [None, Some(SheetSelector::Index(1))] {
        assert_eq!(transparent(&pages, page), Some(Value::Null));
    }
    let corner = [
        (0, 0, 2, [200, 40, 40, 255], 0),
        (0, 0, 4, [40, 200, 40, 255], 0),
    ];
    let clear = animation_fixtures::webp(4, true, &corner);
    let clear = write_file(dir.path(), "clear.webp", clear);
    assert_eq!(transparent(&clear, None), Some(json!(true)));
}

#[test]
fn a_picture_whose_pixels_were_not_read_is_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let drawing = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="4" height="8"/></svg>"#;
    let drawing = write_file(dir.path(), "logo.svg", drawing);
    assert_eq!(transparent(&drawing, None), Some(Value::Null));
    let huge = animation_fixtures::apng_declaring(16_000, 16_000);
    let huge = write_file(dir.path(), "huge.png", huge);
    assert_eq!(transparent(&huge, None), Some(Value::Null));
}
