use crate::common::options::options_for as to;
use iqleb_core::{allowed_outputs, convert, InputFormat, OutputFormat};

use super::psd_builder;

fn composite(dir: &tempfile::TempDir, name: &str, side: u32) -> std::path::PathBuf {
    let plane = (0..side * side).map(|i| (i % 251) as u8);
    let planes: Vec<u8> = plane.clone().chain(plane.clone()).chain(plane).collect();
    psd_builder::Psd::rgb(side, side, &planes).write(dir, name)
}

#[test]
fn photoshop_files_offer_both_icon_formats() {
    for extension in ["psd", "psb"] {
        let input = InputFormat::from_extension(extension).unwrap();
        for output in [OutputFormat::Ico, OutputFormat::Icns] {
            assert!(allowed_outputs(input).contains(&output), ".{extension}");
        }
    }
}

#[test]
fn a_256_pixel_composite_converts_to_both_icons_with_the_composite_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let source = composite(&dir, "art.psd", 256);
    let expected = iqleb_image::decode_from_path(&source).unwrap().to_rgba8().2;
    for format in [OutputFormat::Ico, OutputFormat::Icns] {
        let made = dir.path().join(format!("made.{}", format.extension()));
        convert(&source, &made, &to(format), |_| {}).unwrap();
        let read = iqleb_image::decode_from_path(&made).unwrap().to_rgba8();
        assert_eq!((read.0, read.1), (256, 256), "{format}");
        assert_eq!(read.2, expected, "{format}");
    }
}

#[test]
fn a_composite_of_another_size_is_refused_with_the_size_list_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let source = composite(&dir, "art.psd", 300);
    for format in [OutputFormat::Ico, OutputFormat::Icns] {
        let made = dir.path().join(format!("made.{}", format.extension()));
        let text = convert(&source, &made, &to(format), |_| {})
            .unwrap_err()
            .to_string();
        assert!(text.contains("300×300 px"), "{text}");
        assert!(
            text.contains("1 to 256 px") || text.contains("16×16, 32×32, 64×64"),
            "{text}"
        );
        assert!(!made.exists());
    }
}
