use super::images_support::{flat, gradient, write_image};
use crate::common::{run_between, run_on_last, stderr_of, stdout_of};

#[test]
fn single_image_conversion_summary_has_no_row_count() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "photo.png", &gradient(8, 8));
    let out = dir.path().join("photo.jpg");

    let output = run_on_last(&["convert"], &input, &["--to", "jpg", "-o"], &out);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));

    let stdout = stdout_of(&output);
    assert!(!stdout.contains("row"), "{stdout}");
    assert!(
        stdout.trim_end().ends_with(&out.display().to_string()),
        "{stdout}"
    );
}

#[test]
fn convert_png_to_jpg_with_quality_and_strip_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "photo.png", &gradient(32, 32));
    let out = dir.path().join("photo.jpg");

    let output = run_on_last(
        &["convert"],
        &input,
        &["--to", "jpg", "--quality", "85", "--strip-metadata", "-o"],
        &out,
    );
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));

    let decoded = iqleb_image::decode_from_path(&out).expect("output must decode");
    assert_eq!((decoded.width(), decoded.height()), (32, 32));
    let bytes = std::fs::read(&out).unwrap();
    assert!(
        !bytes.windows(4).any(|w| w == b"Exif"),
        "the output carries an EXIF block"
    );
}

#[test]
fn quality_changes_the_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "photo.png", &gradient(64, 64));

    let mut sizes = Vec::new();
    for quality in ["5", "95"] {
        let out = dir.path().join(format!("q{quality}.jpg"));
        let output = run_on_last(
            &["convert"],
            &input,
            &["--to", "jpg", "--quality", quality, "-o"],
            &out,
        );
        assert!(output.status.success());
        sizes.push(std::fs::read(&out).unwrap());
    }
    assert_ne!(
        sizes[0], sizes[1],
        "quality 5 and 95 produced identical files"
    );
    assert!(
        sizes[0].len() < sizes[1].len(),
        "quality 5 should compress harder than 95 ({} vs {} bytes)",
        sizes[0].len(),
        sizes[1].len()
    );
}

#[test]
fn every_image_target_spelling_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "photo.png", &gradient(16, 16));

    for (spelling, extension) in [
        ("png", "png"),
        ("jpeg", "jpg"),
        ("jpg", "jpg"),
        ("bmp", "bmp"),
        ("tiff", "tiff"),
        ("tif", "tiff"),
        ("webp", "webp"),
        ("gif", "gif"),
    ] {
        let out = dir.path().join(format!("as-{spelling}.{extension}"));
        let output = run_on_last(&["convert"], &input, &["--to", spelling, "-o"], &out);
        assert!(
            output.status.success(),
            "--to {spelling}: {}",
            stderr_of(&output)
        );
        let decoded = iqleb_image::decode_from_path(&out).expect("output must decode");
        assert_eq!((decoded.width(), decoded.height()), (16, 16), "{spelling}");
    }
}

#[test]
fn an_image_to_a_tabular_target_is_refused_with_a_family_message() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "photo.png", &gradient(16, 16));

    let output = run_between(&["convert"], &input, &["--to", "csv"]);
    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(stderr.contains("image"), "{stderr}");
    assert!(
        !stderr.contains("possible values"),
        "clap rejected it: {stderr}"
    );
}

#[test]
fn same_format_alias_and_case_inputs_need_an_explicit_destination() {
    let dir = tempfile::tempdir().unwrap();
    let image = gradient(8, 8);
    for (name, to) in [
        ("snap.jpeg", "jpeg"),
        ("scan.tif", "tiff"),
        ("UPPER.PNG", "png"),
    ] {
        let input = write_image(dir.path(), name, &image);
        let before: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        let output = run_between(&["convert"], &input, &["--to", to]);
        assert!(!output.status.success(), "{name}");
        assert!(
            stderr_of(&output).contains("needs an explicit destination"),
            "{name}: {}",
            stderr_of(&output)
        );
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            before.len(),
            "{name}"
        );
    }
}

#[test]
fn json_results_for_image_conversions_have_no_rows() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "in.png", &flat(8, [1, 2, 3, 255]));
    for target in ["png", "jpg", "webp", "bmp", "tiff", "gif"] {
        let output = run_on_last(
            &["convert", "--json"],
            &input,
            &["--to", target, "-o"],
            dir.path().join(format!("out.{target}")),
        );
        assert_eq!(output.status.code(), Some(0), "{target}");
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let entry = value["results"][0].as_object().unwrap();
        assert_eq!(entry["status"], "converted", "{target}");
        assert!(!entry.contains_key("rows"), "{target}: {value}");
    }
}
