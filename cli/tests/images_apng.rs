use super::images_support::{animation_fixtures, brightest_channel};
use crate::common::{
    inspect_json, run_between, run_on, run_on_last, stderr_of, stdout_of, write_file,
};
use std::path::{Path, PathBuf};

fn spinner_png(dir: &Path) -> PathBuf {
    write_file(dir, "spinner.png", animation_fixtures::apng())
}

#[test]
fn inspect_reports_the_frame_count_of_an_animated_png() {
    let dir = tempfile::tempdir().unwrap();
    let input = spinner_png(dir.path());

    let value = inspect_json(&input);
    assert_eq!(value["image"]["frames"], 3);
    assert!(value["notes"].to_string().contains("3 frames"), "{value}");

    let output = run_on(&["inspect"], &input);
    assert!(stdout_of(&output).contains("frames:  3"));
    assert!(stderr_of(&output).contains("--page all"));
}

#[test]
fn converting_an_animated_png_without_page_says_frames_were_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let input = spinner_png(dir.path());
    let out = dir.path().join("spinner.webp");

    let output = run_on_last(&["convert"], &input, &["--to", "webp", "-o"], &out);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(
        stderr_of(&output).contains("holds 3 frames; converted the first"),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn page_all_writes_one_file_per_animated_png_frame() {
    let dir = tempfile::tempdir().unwrap();
    let input = spinner_png(dir.path());

    let output = run_between(&["convert"], &input, &["--to", "bmp", "--page", "all"]);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    for (n, channel) in [(1, 0), (2, 1), (3, 2)] {
        let path = dir.path().join(format!("spinner-{n}.bmp"));
        assert!(path.exists(), "{} was not written", path.display());
        assert_eq!(brightest_channel(&path), channel);
    }
    assert!(!dir.path().join("spinner-4.bmp").exists());
}

#[test]
fn page_converts_the_selected_animated_png_frame() {
    let dir = tempfile::tempdir().unwrap();
    let input = spinner_png(dir.path());
    let out = dir.path().join("second.gif");

    let output = run_on_last(
        &["convert"],
        &input,
        &["--to", "gif", "--page", "1", "-o"],
        &out,
    );
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert_eq!(brightest_channel(&out), 1);
}
