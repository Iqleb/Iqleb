use crate::common::{core_fixture, iqleb, stderr_of};
use std::path::{Path, PathBuf};

pub(crate) fn fixture(name: &str) -> PathBuf {
    core_fixture("video").join(name)
}

pub(crate) fn convert(
    to: &str,
    input: &Path,
    output: &Path,
    extra: &[&str],
) -> std::process::Output {
    iqleb()
        .arg("convert")
        .args(["--to", to])
        .args(extra)
        .arg("-o")
        .arg(output)
        .arg(input)
        .output()
        .unwrap()
}

#[test]
fn a_flac_track_is_extracted_to_flac_and_wav_and_announces_the_beta_route() {
    let dir = tempfile::tempdir().unwrap();
    for (to, magic) in [("flac", &b"fLaC"[..]), ("wav", &b"RIFF"[..])] {
        let output = dir.path().join(format!("track.{to}"));
        let run = convert(to, &fixture("mkv-h264-flac.mkv"), &output, &[]);
        assert!(run.status.success(), "{}", stderr_of(&run));
        assert!(std::fs::read(&output).unwrap().starts_with(magic));
        let stderr = stderr_of(&run);
        assert!(
            stderr.contains(&format!("beta-routes.md#mkv-to-{to}")),
            "{stderr}"
        );
    }
}

#[test]
fn aac_video_audio_is_refused_by_name_for_wav_and_copied_into_m4a() {
    let dir = tempfile::tempdir().unwrap();
    let refused = dir.path().join("track.wav");
    let run = convert("wav", &fixture("mp4-h264-aac.mp4"), &refused, &[]);
    assert!(!run.status.success());
    assert!(stderr_of(&run).contains("AAC"), "{}", stderr_of(&run));
    assert!(!refused.exists());
    let copied = dir.path().join("track.m4a");
    let run = convert("m4a", &fixture("mp4-h264-aac.mp4"), &copied, &[]);
    assert!(run.status.success(), "{}", stderr_of(&run));
    assert!(std::fs::metadata(&copied).unwrap().len() > 1_000);
}

#[test]
fn an_audio_stream_past_the_last_stream_is_refused_before_output() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("track.flac");
    let run = convert(
        "flac",
        &fixture("mkv-h264-flac.mkv"),
        &output,
        &["--audio-stream", "9"],
    );
    assert!(!run.status.success());
    assert!(
        stderr_of(&run).contains("no stream 9"),
        "{}",
        stderr_of(&run)
    );
    assert!(!output.exists());
}
