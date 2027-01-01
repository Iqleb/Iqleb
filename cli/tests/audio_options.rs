use crate::audio_routes::pcm_wav;
use crate::common::{inspect_json, iqleb, stderr_of};
use serde_json::Value;

fn convert(
    args: &[&str],
    input: &std::path::Path,
    output: &std::path::Path,
) -> std::process::Output {
    iqleb()
        .arg("convert")
        .args(args)
        .arg("-o")
        .arg(output)
        .arg(input)
        .output()
        .unwrap()
}

fn audio_of(path: &std::path::Path) -> Value {
    let json = inspect_json(path);
    json["audio"].clone()
}

#[test]
fn sample_rate_and_channels_set_the_written_stream_and_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let input = pcm_wav(dir.path(), "song.wav");
    let output = dir.path().join("song.flac");
    let result = convert(
        &["--sample-rate", "22050", "--channels", "1"],
        &input,
        &output,
    );
    assert!(result.status.success(), "{}", stderr_of(&result));
    let audio = audio_of(&output);
    assert_eq!(audio["sampleRate"], 22_050);
    assert_eq!(audio["channels"], 1);
    let stderr = stderr_of(&result);
    assert!(stderr.contains("from 44100 Hz to 22050 Hz"), "{stderr}");
    assert!(stderr.contains("stereo down to mono"), "{stderr}");
}

#[test]
fn omitting_the_options_keeps_the_source_stream() {
    let dir = tempfile::tempdir().unwrap();
    let input = pcm_wav(dir.path(), "song.wav");
    let output = dir.path().join("song.aiff");
    let result = convert(&[], &input, &output);
    assert!(result.status.success(), "{}", stderr_of(&result));
    let audio = audio_of(&output);
    assert_eq!(audio["sampleRate"], 44_100);
    assert_eq!(audio["channels"], 2);
}

#[test]
fn same_format_output_needs_an_encoding_option() {
    let dir = tempfile::tempdir().unwrap();
    let input = pcm_wav(dir.path(), "song.wav");
    let refused = dir.path().join("refused.wav");
    assert!(!convert(&[], &input, &refused).status.success());
    assert!(!refused.exists());

    let mono = dir.path().join("mono.wav");
    let result = convert(&["--channels", "1"], &input, &mono);
    assert!(result.status.success(), "{}", stderr_of(&result));
    assert_eq!(audio_of(&mono)["channels"], 1);
}

#[test]
fn quality_and_bitrate_are_refused_by_codecs_without_them() {
    let dir = tempfile::tempdir().unwrap();
    let input = pcm_wav(dir.path(), "song.wav");
    for (args, setting, name) in [
        (
            ["--audio-quality", "balanced"],
            "quality preset",
            "song.flac",
        ),
        (["--bitrate", "128"], "bitrate", "song.flac"),
        (["--audio-quality", "high"], "quality preset", "again.wav"),
    ] {
        let output = dir.path().join(name);
        let result = convert(&args, &input, &output);
        assert_eq!(result.status.code(), Some(1), "{}", stderr_of(&result));
        assert!(
            stderr_of(&result).contains(&format!("has no {setting} setting")),
            "{}",
            stderr_of(&result)
        );
        assert!(!output.exists());
    }
}

#[test]
fn out_of_range_or_conflicting_values_are_usage_errors() {
    let dir = tempfile::tempdir().unwrap();
    let input = pcm_wav(dir.path(), "song.wav");
    let output = dir.path().join("song.flac");
    for args in [
        &["--sample-rate", "999"][..],
        &["--sample-rate", "768001"],
        &["--channels", "0"],
        &["--channels", "33"],
        &["--bitrate", "0"],
        &["--audio-quality", "best"],
        &["--audio-quality", "high", "--bitrate", "192"],
    ] {
        assert_eq!(
            convert(args, &input, &output).status.code(),
            Some(2),
            "{args:?}"
        );
    }
}
