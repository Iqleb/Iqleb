use crate::common;
use crate::images_support::animation_fixtures;

use common::{iqleb, stderr_of, stdout_of, write_file};
use std::path::Path;

fn page_all(dir: &Path, inputs: &[&str], extra: &[&str]) -> String {
    let output = iqleb()
        .current_dir(dir)
        .arg("convert")
        .args(inputs)
        .args(["--page", "all", "--to", "pnm", "--output-dir", "out"])
        .args(extra)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    stdout_of(&output)
}

fn written(dir: &Path) -> Vec<(String, String)> {
    let mut files: Vec<_> = std::fs::read_dir(dir.join("out"))
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let bytes = std::fs::read(entry.path()).unwrap();
            (
                entry.file_name().to_string_lossy().into_owned(),
                String::from_utf8_lossy(&bytes[..2]).into_owned(),
            )
        })
        .collect();
    files.sort();
    files
}

#[test]
fn every_frame_is_named_after_the_variant_it_holds() {
    let dir = tempfile::tempdir().unwrap();
    crate::images_support::animated_gif(dir.path(), "an.gif");
    write_file(dir.path(), "moving.png", animation_fixtures::apng());
    write_file(
        dir.path(),
        "moving.webp",
        animation_fixtures::animated_webp(),
    );
    let mut opaque = animation_fixtures::animated_webp();
    opaque[20] &= !0x10;
    write_file(dir.path(), "opaque.webp", opaque);
    image::GrayImage::from_pixel(4, 4, image::Luma([90]))
        .save(dir.path().join("grey.bmp"))
        .unwrap();
    image::RgbImage::from_pixel(4, 4, image::Rgb([90, 20, 20]))
        .save(dir.path().join("colour.bmp"))
        .unwrap();
    for input in [
        "an.gif",
        "moving.png",
        "moving.webp",
        "opaque.webp",
        "grey.bmp",
        "colour.bmp",
    ] {
        let plan = page_all(dir.path(), &[input], &["--dry-run"]);
        page_all(dir.path(), &[input], &[]);
        for (name, magic) in written(dir.path()) {
            let extension = match magic.as_str() {
                "P5" => ".pgm",
                "P6" => ".ppm",
                "P7" => ".pam",
                other => panic!("{name} starts with {other}"),
            };
            assert!(name.ends_with(extension), "{name} starts with {magic}");
            assert!(plan.contains(&name), "{name}: {plan}");
        }
        std::fs::remove_dir_all(dir.path().join("out")).unwrap();
    }
}

#[test]
fn pages_that_can_differ_in_layout_keep_the_name_every_variant_shares() {
    let dir = tempfile::tempdir().unwrap();
    crate::images_support::multipage_tiff(dir.path(), "scan.tif");
    page_all(dir.path(), &["scan.tif"], &[]);
    let names: Vec<_> = written(dir.path())
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["scan-1.pnm", "scan-2.pnm", "scan-3.pnm"]);
}
