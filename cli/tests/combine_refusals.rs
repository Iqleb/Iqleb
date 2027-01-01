use crate::common;

use crate::dry_run_option_refusals::assert_plan_agrees_with_run;
use common::{iqleb, stderr_of, stdout_of, write_file};
use std::path::Path;
use std::process::Output;

const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#c00"/></svg>"##;

fn folder() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    image::RgbaImage::new(16, 16)
        .save(dir.path().join("i.png"))
        .unwrap();
    write_file(dir.path(), "a.csv", "a\n1\n");
    write_file(dir.path(), "s.svg", SVG);
    dir
}

fn combine(dir: &Path, args: &[&str]) -> Output {
    iqleb()
        .current_dir(dir)
        .args(["convert", "--combine"])
        .args(args)
        .output()
        .unwrap()
}

fn assert_refused(dir: &Path, args: &[&str], message: &str) {
    let output = combine(dir, args);
    assert_eq!(output.status.code(), Some(1), "{args:?}");
    assert!(
        stderr_of(&output).contains(message),
        "{args:?}: {}",
        stderr_of(&output)
    );
    assert_plan_agrees_with_run(dir, &[args, &["--combine"]].concat());
}

#[test]
fn an_input_that_is_not_an_image_is_named_with_the_real_reason() {
    let dir = folder();
    for output in ["q.pdf", "q.ico", "q.icns"] {
        assert_refused(
            dir.path(),
            &["i.png", "a.csv", "-o", output],
            "--combine takes only image files, and 'a.csv' is not one (CSV).",
        );
        assert!(!dir.path().join(output).exists());
    }
    let json = combine(dir.path(), &["i.png", "a.csv", "-o", "q.pdf", "--json"]);
    let document: serde_json::Value = serde_json::from_str(&stdout_of(&json)).unwrap();
    assert_eq!(
        document["results"][0]["errorKind"],
        "unsupported-conversion"
    );
    assert_eq!(document["results"][0]["inputs"][1], "a.csv");
}

#[test]
fn options_for_another_kind_of_input_are_refused() {
    let dir = folder();
    for (option, value, message) in [
        (
            "--video-stream",
            "1",
            "--video-stream only applies to video input, not PNG input.",
        ),
        (
            "--audio-stream",
            "1",
            "--audio-stream only applies to video input, not PNG input.",
        ),
        (
            "--dpi",
            "100",
            "a slide resolution applies only to a presentation converted to images",
        ),
        (
            "--svg-size",
            "2x",
            "a raster size applies only to SVG input",
        ),
    ] {
        for output in ["q.pdf", "q.ico"] {
            assert_refused(dir.path(), &["i.png", "-o", output, option, value], message);
            assert!(!dir.path().join(output).exists());
        }
    }
}

#[test]
fn an_svg_size_still_applies_to_the_svg_inputs() {
    let dir = folder();
    for args in [
        &["s.svg", "-o", "q.pdf", "--svg-size", "2x"][..],
        &["s.svg", "i.png", "-o", "q.ico", "--svg-size", "2x"],
    ] {
        for extra in [&["--dry-run"][..], &[]] {
            let output = combine(dir.path(), &[args, extra].concat());
            assert!(output.status.success(), "{args:?}: {}", stderr_of(&output));
        }
    }
}
