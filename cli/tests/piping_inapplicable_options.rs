use crate::common;

use common::{iqleb, run_with_stdin, stderr_of, stdout_of, write_file};

const CSV: &str = "a,b\n1,2\n";
const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="#c00"/></svg>"##;

const CASES: [(&str, &str, &str); 4] = [
    (
        "--svg-size",
        "2x",
        "a raster size applies only to SVG input",
    ),
    (
        "--dpi",
        "100",
        "a slide resolution applies only to a presentation converted to images",
    ),
    (
        "--video-stream",
        "1",
        "--video-stream only applies to video input, not CSV input.",
    ),
    (
        "--audio-stream",
        "1",
        "--audio-stream only applies to video input, not CSV input.",
    ),
];

#[test]
fn an_option_for_another_kind_of_input_is_refused_on_the_way_to_stdout() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", CSV);
    for (option, value, refusal) in CASES {
        let output = iqleb()
            .current_dir(dir.path())
            .args(["convert", "a.csv", "-o", "-", "--to", "json", option, value])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{option}");
        assert_eq!(stdout_of(&output), "", "{option}");
        assert!(
            stderr_of(&output).contains(refusal),
            "{option}: {}",
            stderr_of(&output)
        );
    }
}

#[test]
fn an_option_for_another_kind_of_input_is_refused_for_stdin() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("q.json");
    for (option, value, refusal) in CASES {
        let output = run_with_stdin(
            &[
                "convert",
                "-",
                "--from",
                "csv",
                option,
                value,
                "-o",
                out.to_str().unwrap(),
            ],
            CSV,
        );
        let stderr = stderr_of(&output);
        assert_eq!(output.status.code(), Some(1), "{option}: {stderr}");
        assert!(stderr.contains(refusal), "{option}: {stderr}");
        assert!(!stderr.contains("standard-input"), "{option}: {stderr}");
        assert!(!out.exists(), "{option}");
    }
}

#[test]
fn an_svg_and_a_deck_from_stdin_keep_their_size_options() {
    let dir = tempfile::tempdir().unwrap();
    let deck = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../core/tests/fixtures/deck-render/decks/small-slide.pptx"
    ))
    .unwrap();
    for (from, stdin, option, value) in [
        ("svg", SVG.as_bytes(), "--svg-size", "2x"),
        ("pptx", &deck, "--dpi", "100"),
    ] {
        let out = dir.path().join(format!("{from}.png"));
        let output = run_with_stdin(
            &[
                "convert",
                "-",
                "--from",
                from,
                option,
                value,
                "-o",
                out.to_str().unwrap(),
            ],
            stdin,
        );
        assert!(output.status.success(), "{from}: {}", stderr_of(&output));
        assert!(out.exists());
    }
}
