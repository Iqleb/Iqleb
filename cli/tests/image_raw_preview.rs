#[path = "../../iqleb-image/tests/support/raw_builder.rs"]
#[allow(dead_code)]
mod raw_builder;

use crate::common::{iqleb, stderr_of, stdout_of, write_file};
use crate::formats_plain_text::format_entry;
use raw_builder::{exif, jpeg, with_segment, Raw};

fn photo(preview: Vec<u8>) -> Vec<u8> {
    Raw {
        sensor: Some((32, 24)),
        orientation: Some(6),
        ..Raw::new(vec![preview])
    }
    .bytes()
}

fn convert(input: &std::path::Path, to: &str, extra: &[&str]) -> std::process::Output {
    let out = input.with_extension(to);
    iqleb()
        .args(["convert", "--to", to, "--json", "-o"])
        .arg(&out)
        .args(extra)
        .arg(input)
        .output()
        .unwrap()
}

fn everything(output: &std::process::Output) -> String {
    format!("{}{}", stderr_of(output), stdout_of(output))
}

fn notes(output: &std::process::Output) -> Vec<String> {
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    report["results"][0]["notes"]
        .as_array()
        .map(|notes| {
            notes
                .iter()
                .map(|note| note.as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default()
}

const PREVIEW_NOTE: &str = "Read the camera's embedded preview, not the sensor data; no demosaic or colour processing by Iqleb.";
const CAMERA_NOTE: &str =
    "EXIF data, such as camera, date and place, is not carried into the output.";

#[test]
fn a_camera_raw_converts_to_png_from_its_own_preview_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "IMG_0001.nef", photo(jpeg(32, 24, 5)));
    let output = convert(&input, "png", &[]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let text = stderr_of(&output);
    assert!(
        text.contains("beta route: raw to png runs normally but is still maturing; its limits are in docs/reference/beta-routes.md#raw-to-png"),
        "{text}"
    );
    assert_eq!(notes(&output), [PREVIEW_NOTE, CAMERA_NOTE]);
    let image = image::open(input.with_extension("png")).unwrap();
    assert_eq!((image.width(), image.height()), (24, 32));
}

#[test]
fn an_untagged_adobe_rgb_preview_adds_the_colour_note() {
    let dir = tempfile::tempdir().unwrap();
    let preview = with_segment(&jpeg(32, 24, 5), &exif(None, Some(65535), None));
    let input = write_file(dir.path(), "IMG_0002.dng", photo(preview));
    let output = convert(&input, "png", &[]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let notes = notes(&output);
    assert_eq!(notes.len(), 3, "{notes:?}");
    assert_eq!(notes[0], PREVIEW_NOTE);
    assert!(notes[1].contains("carries no colour profile"), "{notes:?}");
    assert_eq!(notes[2], CAMERA_NOTE);
}

#[test]
fn a_camera_raw_converts_to_pdf_with_the_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "IMG_0003.cr2", photo(jpeg(32, 24, 5)));
    let output = convert(&input, "pdf", &[]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(notes(&output), [PREVIEW_NOTE, CAMERA_NOTE]);
    assert!(std::fs::read(input.with_extension("pdf"))
        .unwrap()
        .starts_with(b"%PDF-"));
}

#[test]
fn fail_on_loss_refuses_a_camera_raw_before_anything_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "IMG_0004.nef", photo(jpeg(32, 24, 5)));
    let output = convert(&input, "png", &["--fail-on-loss"]);
    assert!(!output.status.success());
    assert!(
        everything(&output).contains("would lose fidelity (rawPreviewOnly)"),
        "{}",
        everything(&output)
    );
    assert!(!input.with_extension("png").exists());
}

#[test]
fn a_reduced_preview_is_refused_by_model_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let raw = Raw {
        exif_size: Some((6000, 4000)),
        ..Raw::new(vec![jpeg(160, 120, 5)])
    };
    let input = write_file(dir.path(), "IMG_0005.nef", raw.bytes());
    let output = convert(&input, "png", &[]);
    assert!(!output.status.success());
    let text = everything(&output);
    assert!(
        text.contains("the Acme X1 stores a 160 \u{d7} 120 preview of a 6000 \u{d7} 4000 picture"),
        "{text}"
    );
    assert!(
        text.contains("export a JPEG or TIFF from your RAW tool"),
        "{text}"
    );
    assert!(!input.with_extension("png").exists());
}

#[test]
fn an_unregistered_raw_extension_is_named_as_a_camera_raw_container() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "DSC00001.ARW", b"II*\0");
    let output = convert(&input, "png", &[]);
    assert!(!output.status.success());
    let text = everything(&output);
    assert!(text.contains(".arw is a camera RAW container whose preview Iqleb does not read; export a JPEG or TIFF from your RAW tool."), "{text}");
}

#[test]
fn the_catalog_lists_raw_as_input_only_with_beta_routes_to_every_image_target() {
    let entry = format_entry("raw");
    assert_eq!(entry["inputOnly"], true);
    assert_eq!(
        entry["allowedOutputs"],
        serde_json::json!([
            "png", "jpg", "bmp", "tiff", "webp", "gif", "tga", "pnm", "qoi", "ico", "icns", "pdf"
        ])
    );
    assert!(entry["maturity"]
        .as_array()
        .unwrap()
        .iter()
        .all(|tier| tier == "beta"));
}
