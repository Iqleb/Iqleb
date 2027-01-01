use crate::audio_routes::pcm_wav;
use crate::common::{convert_in, stderr_of, stdout_of};
use serde_json::Value;
use std::path::Path;

const DECKS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../core/tests/fixtures/deck-render/decks"
);

fn convert(dir: &Path, args: &[&str]) -> std::process::Output {
    let output = convert_in(dir, args);
    assert!(output.status.success(), "{}", stderr_of(&output));
    output
}

fn json_result(dir: &Path, args: &[&str]) -> Value {
    let mut args = args.to_vec();
    args.push("--json");
    let value: Value = serde_json::from_str(&stdout_of(&convert(dir, &args))).unwrap();
    value["results"][0].clone()
}

#[test]
fn an_audio_conversion_reports_no_rows() {
    let dir = tempfile::tempdir().unwrap();
    pcm_wav(dir.path(), "t.wav");
    for target in ["aiff", "caf", "flac", "au"] {
        let stdout = stdout_of(&convert(dir.path(), &["t.wav", "--to", target]));
        assert!(!stdout.contains("row"), "{target}: {stdout}");
        let json_target = format!("j.{target}");
        let result = json_result(dir.path(), &["t.wav", "-o", &json_target]);
        assert_eq!(result["status"], "converted", "{target}: {result}");
        assert!(result.get("rows").is_none(), "{target}: {result}");
    }
}

#[test]
fn a_presentation_conversion_reports_no_rows() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(
        format!("{DECKS}/multi-slide.pptx"),
        dir.path().join("deck.pptx"),
    )
    .unwrap();
    for target in ["png", "pdf"] {
        let result = json_result(dir.path(), &["deck.pptx", "--to", target]);
        assert_eq!(result["status"], "converted", "{target}: {result}");
        assert!(result.get("rows").is_none(), "{target}: {result}");
    }
}
