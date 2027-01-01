use crate::audio_routes::pcm_wav;
use crate::common::{iqleb, run_on, run_on_two, stderr_of, stdout_of};
use serde_json::Value;

fn flac_copy(dir: &std::path::Path) -> std::path::PathBuf {
    let wav = pcm_wav(dir, "song.wav");
    let flac = dir.join("song.flac");
    let made = run_on_two(&["convert", "-o"], &flac, &wav);
    assert!(made.status.success(), "{}", stderr_of(&made));
    flac
}

fn assert_names_encoding_options(stderr: &str, flac: bool) {
    assert!(stderr.contains("already in that format"), "{stderr}");
    assert!(stderr.contains("--sample-rate"), "{stderr}");
    assert!(stderr.contains("--channels"), "{stderr}");
    assert_eq!(stderr.contains("--flac-level"), flac, "{stderr}");
    assert!(
        !stderr.split_whitespace().any(|word| word.starts_with("-o")),
        "{stderr}"
    );
    assert!(!stderr.contains("--output-dir"), "{stderr}");
    assert!(!stderr.contains("recompressed"), "{stderr}");
    assert!(!stderr.contains("beta route"), "{stderr}");
}

#[test]
fn a_wav_to_wav_names_the_encoding_options_alone_and_single() {
    let dir = tempfile::tempdir().unwrap();
    let input = pcm_wav(dir.path(), "t.wav");
    let output = run_on(&["convert", "--to", "wav"], &input);
    assert_eq!(output.status.code(), Some(1));
    assert_names_encoding_options(&stderr_of(&output), false);
}

#[test]
fn a_wav_batch_to_wav_names_the_encoding_options_for_each_input() {
    let dir = tempfile::tempdir().unwrap();
    let first = pcm_wav(dir.path(), "t.wav");
    let second = pcm_wav(dir.path(), "t2.wav");
    let output = run_on_two(&["convert", "--to", "wav"], &first, &second);
    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert_names_encoding_options(&stderr, false);
    assert_eq!(
        stderr.matches("already in that format").count(),
        2,
        "{stderr}"
    );
}

#[test]
fn a_flac_to_flac_names_the_flac_level_and_prints_no_beta_line() {
    let dir = tempfile::tempdir().unwrap();
    let flac = flac_copy(dir.path());
    for args in [vec!["--to", "flac"], vec!["-o", "t7.flac"]] {
        let output = iqleb()
            .current_dir(dir.path())
            .arg("convert")
            .args(&args)
            .arg(&flac)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert_names_encoding_options(&stderr_of(&output), true);
        assert!(!dir.path().join("t7.flac").exists());
    }
}

#[test]
fn a_flac_batch_to_flac_names_the_flac_level() {
    let dir = tempfile::tempdir().unwrap();
    let flac = flac_copy(dir.path());
    let second = dir.path().join("other.flac");
    std::fs::copy(&flac, &second).unwrap();
    let output = iqleb()
        .args(["convert", "--to", "flac", "--output-dir"])
        .arg(dir.path().join("out"))
        .arg(&flac)
        .arg(&second)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(stderr.contains("--flac-level"), "{stderr}");
    assert!(!stderr.contains("beta route"), "{stderr}");
}

#[test]
fn an_encoding_option_still_makes_a_wav_to_wav_legal() {
    let dir = tempfile::tempdir().unwrap();
    let input = pcm_wav(dir.path(), "t.wav");
    let output = run_on_two(
        &["convert", "--to", "wav", "--channels", "1", "-o"],
        dir.path().join("mono.wav"),
        &input,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
}

#[test]
fn json_and_dry_run_carry_the_same_refusal_and_kind() {
    let dir = tempfile::tempdir().unwrap();
    let input = pcm_wav(dir.path(), "t.wav");
    let json = run_on(&["convert", "--to", "wav", "--json"], &input);
    assert_eq!(json.status.code(), Some(1));
    let summary: Value = serde_json::from_str(&stdout_of(&json)).unwrap();
    let result = &summary["results"][0];
    assert_eq!(result["errorKind"], "unsupported-conversion");
    assert_names_encoding_options(result["error"].as_str().unwrap(), false);

    let plan = run_on(&["convert", "--to", "wav", "--dry-run"], &input);
    let text = format!("{}{}", stdout_of(&plan), stderr_of(&plan));
    assert_names_encoding_options(&text, false);

    let sized = run_on(
        &["convert", "--to", "wav", "--dry-run", "--max-size", "1KB"],
        &input,
    );
    let text = format!("{}{}", stdout_of(&sized), stderr_of(&sized));
    assert_names_encoding_options(&text, false);
}

#[test]
fn a_flac_from_standard_input_is_refused_without_the_beta_line() {
    let dir = tempfile::tempdir().unwrap();
    let flac = flac_copy(dir.path());
    let output = iqleb()
        .current_dir(dir.path())
        .args([
            "convert", "-", "--from", "flac", "--to", "flac", "-o", "s.flac",
        ])
        .stdin(std::fs::File::open(&flac).unwrap())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_names_encoding_options(&stderr_of(&output), true);
    assert!(!dir.path().join("s.flac").exists());
}
