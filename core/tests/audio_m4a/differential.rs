use std::path::Path;
use std::process::{Command, Stdio};

use iqleb_core::OutputFormat;

use super::support::*;

fn ffmpeg(args: &[&str]) {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args(args)
        .stdin(Stdio::null())
        .status()
        .expect("ffmpeg on the path");
    assert!(status.success(), "ffmpeg {args:?}");
}

fn ffmpeg_pcm(input: &Path, format: &str) -> Vec<u8> {
    let output = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(input)
        .args(["-map", "0:a", "-f", format, "-"])
        .stdin(Stdio::null())
        .output()
        .expect("ffmpeg on the path");
    assert!(output.status.success());
    output.stdout
}

#[test]
#[ignore = "development only: needs ffmpeg on the path"]
fn ffmpeg_decodes_every_fixture_to_the_samples_iqleb_decodes() {
    for (name, format) in [
        ("stereo16", "s16le"),
        ("surround16", "s16le"),
        ("octo16", "s16le"),
        ("noise16", "s16le"),
        ("tagged", "s16le"),
        ("mono24", "s24le"),
    ] {
        assert_eq!(
            decode_to_wav(&fixture(name)).unwrap(),
            ffmpeg_pcm(&fixture(name), format),
            "{name}"
        );
    }
}

#[test]
#[ignore = "development only: needs ffmpeg on the path"]
fn wav_through_ffmpeg_alac_and_back_through_iqleb_is_bit_exact() {
    let dir = tempfile::tempdir().unwrap();
    for (depth, channels, sample_format) in [
        (Depth::S16, 1, "s16p"),
        (Depth::S16, 2, "s16p"),
        (Depth::S24, 2, "s32p"),
        (Depth::S16, 6, "s16p"),
    ] {
        let source = signal(depth, channels, 50_000);
        let wav_path = write(
            dir.path(),
            "source.wav",
            &wav(44_100, channels as u16, depth, &source),
        );
        let m4a = dir.path().join("through.m4a");
        ffmpeg(&[
            "-i",
            wav_path.to_str().unwrap(),
            "-c:a",
            "alac",
            "-sample_fmt",
            sample_format,
            m4a.to_str().unwrap(),
        ]);
        assert_eq!(
            decode_to_wav(&m4a).unwrap(),
            source,
            "{depth:?} x{channels}"
        );
        let flac = dir.path().join("through.flac");
        run(&m4a, &flac, OutputFormat::Flac).unwrap();
        let back = dir.path().join("back.wav");
        run(&flac, &back, OutputFormat::Wav).unwrap();
        assert_eq!(parse_wav(&std::fs::read(&back).unwrap()).data, source);
        let _ = std::fs::remove_file(&back);
    }
}
