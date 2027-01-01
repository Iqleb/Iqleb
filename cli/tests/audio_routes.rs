use crate::common;

use common::{formats_json, inspect_json, run_on, run_on_two, stderr_of};
use serde_json::Value;

pub(crate) fn pcm_wav(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let frames = 6_000_u32;
    let mut data = Vec::new();
    for frame in 0..frames {
        let left = ((frame as f64 * 0.05).sin() * 12_000.0) as i16;
        let right = ((frame as f64 * 0.031).sin() * 9_000.0) as i16;
        data.extend(left.to_le_bytes());
        data.extend(right.to_le_bytes());
    }
    let mut file = b"RIFF".to_vec();
    file.extend((36 + data.len() as u32).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    file.extend([1, 0, 2, 0]);
    file.extend(44_100_u32.to_le_bytes());
    file.extend((44_100_u32 * 4).to_le_bytes());
    file.extend([4, 0, 16, 0]);
    file.extend(b"data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(&data);
    common::write_file(dir, name, file)
}

fn data_chunk(path: &std::path::Path) -> Vec<u8> {
    let bytes = std::fs::read(path).unwrap();
    let at = bytes
        .windows(4)
        .position(|window| window == b"data")
        .unwrap();
    let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
    bytes[at + 8..at + 8 + size].to_vec()
}

#[test]
fn a_wav_converts_to_flac_and_aiff_and_back_without_changing_a_sample() {
    let dir = tempfile::tempdir().unwrap();
    let input = pcm_wav(dir.path(), "song.wav");
    let flac = dir.path().join("song.flac");
    let aiff = dir.path().join("song.aiff");
    let back = dir.path().join("back.wav");
    for (from, to) in [(&input, &flac), (&flac, &aiff), (&aiff, &back)] {
        let output = run_on_two(&["convert", "-o"], to, from);
        assert!(output.status.success(), "{}", stderr_of(&output));
    }
    assert_eq!(data_chunk(&back), data_chunk(&input));
}

#[test]
fn a_flac_route_prints_the_beta_line_and_a_pcm_route_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let input = pcm_wav(dir.path(), "song.wav");
    let flac = run_on_two(&["convert", "-o"], dir.path().join("a.flac"), &input);
    assert!(
        stderr_of(&flac).contains("beta route: wav to flac"),
        "{}",
        stderr_of(&flac)
    );
    let aiff = run_on_two(&["convert", "-o"], dir.path().join("a.aiff"), &input);
    assert!(
        !stderr_of(&aiff).contains("beta route"),
        "{}",
        stderr_of(&aiff)
    );
}

#[test]
fn flac_to_flac_needs_a_level_and_a_level_changes_the_file_not_the_audio() {
    let dir = tempfile::tempdir().unwrap();
    let input = pcm_wav(dir.path(), "song.wav");
    let flac = dir.path().join("song.flac");
    assert!(run_on_two(&["convert", "-o"], &flac, &input)
        .status
        .success());

    let again = dir.path().join("again.flac");
    let refused = run_on_two(&["convert", "-o"], &again, &flac);
    assert!(!refused.status.success());
    assert!(!again.exists());

    let low = dir.path().join("low.flac");
    let output = run_on_two(&["convert", "--flac-level", "0", "-o"], &low, &flac);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let back = dir.path().join("back.wav");
    assert!(run_on_two(&["convert", "-o"], &back, &low).status.success());
    assert_eq!(data_chunk(&back), data_chunk(&input));
}

#[test]
fn json_results_carry_each_routes_tier() {
    let dir = tempfile::tempdir().unwrap();
    let input = pcm_wav(dir.path(), "song.wav");
    for (target, tier) in [("a.aiff", "stable"), ("a.flac", "beta")] {
        let output = run_on_two(
            &["convert", "--json", "-o"],
            dir.path().join(target),
            &input,
        );
        assert!(output.status.success(), "{}", stderr_of(&output));
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(result["results"][0]["status"], "converted", "{target}");
        assert_eq!(result["results"][0]["maturity"], tier, "{target}");
    }
}

#[test]
fn inspect_prints_the_stream_and_json_carries_the_audio_section() {
    let dir = tempfile::tempdir().unwrap();
    let input = pcm_wav(dir.path(), "song.wav");
    let text = run_on(&["inspect"], &input);
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(text.contains("format:  WAV"), "{text}");
    assert!(text.contains("rate:    44,100 Hz"), "{text}");
    assert!(text.contains("channels: 2"), "{text}");
    assert!(text.contains("bits:    16"), "{text}");

    let json = inspect_json(&input);
    assert_eq!(json["family"], "audio");
    assert_eq!(json["audio"]["sampleRate"], 44_100);
    assert_eq!(json["audio"]["bitDepth"], 16);
}

#[test]
fn formats_lists_the_three_audio_formats_with_their_route_tiers() {
    let listing = formats_json();
    let entry = |name: &str| {
        listing["formats"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["canonicalFormat"] == name)
            .unwrap()
            .clone()
    };
    assert_eq!(entry("wav")["family"], "audio");
    assert_eq!(
        entry("wav")["allowedOutputs"],
        serde_json::json!(["wav", "aiff", "flac", "m4a", "caf", "au"])
    );
    assert_eq!(
        entry("wav")["maturity"],
        serde_json::json!(["stable", "stable", "beta", "beta", "beta", "beta"])
    );
    assert_eq!(
        entry("flac")["maturity"],
        serde_json::json!(["beta", "beta", "beta", "beta", "beta", "beta"])
    );
    assert_eq!(listing["familyAvailability"]["audio"]["available"], true);
}

#[test]
fn a_damaged_audio_file_is_a_read_failure_and_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = common::write_file(dir.path(), "bad.wav", b"RIFF....WAVEjunk");
    let out = dir.path().join("bad.flac");
    let output = run_on_two(&["convert", "-o"], &out, &input);
    assert!(!output.status.success());
    assert!(!out.exists());
}
