use super::images_support::{animated_gif, gradient, write_image};
use crate::common::{run_between, run_on_two, run_with_stdin, stderr_of, stdout_of};

#[test]
fn jfif_stdin_is_accepted_by_from() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_image(dir.path(), "photo.jpg", &gradient(16, 16));
    let bytes = std::fs::read(&source).unwrap();
    let expected = iqleb_image::decode_from_path(&source).expect("source JPEG must decode");
    let out = dir.path().join("piped.png");

    let output = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "jfif",
            "--to",
            "png",
            "-o",
            out.to_str().unwrap(),
        ],
        bytes,
    );
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let decoded = iqleb_image::decode_from_path(&out).expect("piped output must decode");
    assert_eq!(decoded.to_rgba8(), expected.to_rgba8());
}

#[test]
fn an_image_can_be_piped_in_but_not_out() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_image(dir.path(), "photo.png", &gradient(16, 16));
    let bytes = std::fs::read(&source).unwrap();
    let out = dir.path().join("piped.jpg");

    let output = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "png",
            "--to",
            "jpg",
            "-o",
            out.to_str().unwrap(),
        ],
        bytes,
    );
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let decoded = iqleb_image::decode_from_path(&out).expect("piped output must decode");
    assert_eq!((decoded.width(), decoded.height()), (16, 16));

    let output = run_between(&["convert"], &source, &["--to", "jpg", "-o", "-"]);
    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(!stderr.trim().is_empty(), "the refusal must say something");
}

#[test]
fn verify_labels_a_lossless_image_conversion_sample_exact() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "photo.png", &gradient(16, 16));
    let out = dir.path().join("photo.webp");

    let output = run_on_two(&["convert", "--verify", "-o"], &out, &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(out.exists());
    assert!(
        stdout_of(&output).contains("✓ verified (sample-exact)"),
        "{}",
        stdout_of(&output)
    );

    let json = dir.path().join("photo-json.png");
    let output = run_on_two(&["convert", "--verify", "--json", "-o"], &json, &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON summary");
    assert_eq!(value["results"][0]["verification"], "sample-exact");
}

#[test]
fn verify_labels_a_lossy_image_conversion_structural_only() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "photo.png", &gradient(16, 16));

    for (name, text) in [("photo.jpg", "jpg"), ("photo.gif", "gif")] {
        let out = dir.path().join(name);
        let output = run_on_two(&["convert", "--verify", "--json", "-o"], &out, &input);
        assert!(output.status.success(), "{text}: {}", stderr_of(&output));
        let value: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("JSON summary");
        assert_eq!(value["results"][0]["verification"], "structural", "{text}");

        let output = run_on_two(
            &["convert", "--verify", "-o"],
            dir.path().join(format!("again.{text}")),
            &input,
        );
        assert!(
            stdout_of(&output).contains("✓ verified (structural only)"),
            "{}",
            stdout_of(&output)
        );
    }
}

#[test]
fn a_conversion_without_verify_reports_no_verification_level() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "photo.png", &gradient(16, 16));
    let output = run_on_two(
        &["convert", "--json", "-o"],
        dir.path().join("photo.webp"),
        &input,
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON summary");
    assert!(value["results"][0].get("verification").is_none());
    assert!(!stdout_of(&output).contains("verified"));
}

#[test]
fn verify_checks_every_frame_of_a_fan_out() {
    let dir = tempfile::tempdir().unwrap();
    let input = animated_gif(dir.path(), "anim.gif");
    let frames = dir.path().join("frames");

    let output = run_on_two(
        &[
            "convert",
            "--page",
            "all",
            "--to",
            "png",
            "--verify",
            "--json",
            "--output-dir",
        ],
        &frames,
        &input,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON summary");
    let results = value["results"].as_array().unwrap();
    assert_eq!(results.len(), 3);
    for result in results {
        assert_eq!(result["verification"], "sample-exact", "{result}");
    }
}

#[test]
fn verify_confirms_a_piped_image_written_to_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_image(dir.path(), "photo.png", &gradient(16, 16));
    let out = dir.path().join("piped.png");

    let output = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "png",
            "--verify",
            "-o",
            out.to_str().unwrap(),
        ],
        std::fs::read(&source).unwrap(),
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(out.exists());
    assert!(
        stdout_of(&output).contains("✓ verified (sample-exact)"),
        "{}",
        stdout_of(&output)
    );
}

#[test]
fn animated_gif_on_stdin_note_names_standard_input_and_does_not_suggest_page_all() {
    let dir = tempfile::tempdir().unwrap();
    let source = animated_gif(dir.path(), "anim.gif");
    let bytes = std::fs::read(&source).unwrap();
    let output = dir.path().join("first.png");

    let out = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "gif",
            "-o",
            output.to_str().unwrap(),
        ],
        bytes,
    );

    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    let stderr = stderr_of(&out);
    assert!(stderr.contains("holds 3 frames"), "stderr: {stderr}");
    assert!(!stderr.contains("iqleb-stdin-"), "stderr: {stderr}");
    assert!(!stderr.contains("--page all"), "stderr: {stderr}");
    assert!(stderr.contains("--page N"), "stderr: {stderr}");
}
