use std::path::{Path, PathBuf};

use serde_json::json;

use super::*;

fn fixture(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../core/tests/fixtures")
        .join(relative)
}

fn options(value: serde_json::Value, to: OutputFormat) -> ConvertOptions {
    let extras: ConvertExtras = serde_json::from_value(value).unwrap();
    extras
        .apply(ConvertOptions {
            to,
            ..Default::default()
        })
        .unwrap()
}

fn png_size(path: &Path) -> (u32, u32) {
    let bytes = std::fs::read(path).unwrap();
    let side = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
    (side(16), side(20))
}

#[test]
fn the_slide_resolution_of_the_request_sizes_the_written_image() {
    let dir = tempfile::tempdir().unwrap();
    let deck = fixture("deck-render/decks/small-slide.pptx");
    let mut sizes = Vec::new();
    for dpi in [96, 192] {
        let output = dir.path().join(format!("slide-{dpi}.png"));
        let mut options = options(json!({ "slideDpi": dpi }), OutputFormat::Png);
        options.sheet = Some(iqleb_core::SheetSelector::Index(0));
        iqleb_core::convert(&deck, &output, &options, |_| {}).unwrap();
        sizes.push(png_size(&output));
    }
    assert_eq!(sizes, [(960, 540), (1920, 1080)]);
}

#[test]
fn the_archive_level_of_the_request_changes_the_written_archive() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.tar");
    let to_tar = ConvertOptions {
        to: OutputFormat::Tar,
        ..Default::default()
    };
    iqleb_core::convert(&fixture("codecs/data.csv.zst"), &input, &to_tar, |_| {}).unwrap();
    let written = |level: u32| {
        let output = dir.path().join(format!("level-{level}.gz"));
        let options = options(json!({ "archiveLevel": level }), OutputFormat::Gz);
        iqleb_core::convert(&input, &output, &options, |_| {}).unwrap();
        std::fs::read(output).unwrap()
    };
    assert_ne!(written(0), written(9));
}

#[test]
fn an_archive_level_for_a_target_without_one_is_refused_by_the_engine() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture("codecs/data.csv.zst");
    let output = dir.path().join("refused.tar");
    let options = options(json!({ "archiveLevel": 3 }), OutputFormat::Tar);
    let error = iqleb_core::convert(&input, &output, &options, |_| {}).unwrap_err();
    let app = crate::error::AppError::from(error);
    assert_eq!(app.kind, "archive-refused");
    assert_eq!(
        app.fields.get("refusal").map(String::as_str),
        Some("archive-level-unsupported")
    );
    assert!(!output.exists());
}
