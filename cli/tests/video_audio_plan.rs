use std::path::{Path, PathBuf};
use std::process::Output;

use crate::common::{core_fixture, iqleb, stderr_of, stdout_of};

fn convert(name: &str, output: &Path, options: &[&str]) -> Output {
    convert_file(&core_fixture(&format!("video/{name}")), output, options)
}

fn convert_file(input: &Path, output: &Path, options: &[&str]) -> Output {
    iqleb()
        .args(["convert", "-o"])
        .arg(output)
        .args(options)
        .arg(input)
        .output()
        .unwrap()
}

#[test]
fn a_dry_run_to_audio_refuses_what_the_run_refuses_with_the_same_words() {
    let dir = tempfile::tempdir().unwrap();
    let mut wrong = Vec::new();
    for (name, target, options) in [
        ("mkv-vp9-rgb.mkv", "a.wav", &[][..]),
        ("mp4-h264-aac.mp4", "a.wav", &[]),
        ("mp4-h264-opus.mp4", "a.flac", &[]),
        ("mp4-h264-aac.mp4", "a.m4a", &["--sample-rate", "22050"]),
        ("mp4-h264-flac.mp4", "a.wav", &["--audio-stream", "9"]),
        (
            "mkv-h264-two-aac-subtitle.mkv",
            "a.m4a",
            &["--fail-on-loss"],
        ),
        ("mkv-h264-flac.mkv", "a.wav", &["--fail-on-loss"]),
    ] {
        let output = dir.path().join(target);
        let run = convert(name, &output, options);
        assert!(!run.status.success(), "{name} to {target}");
        let run = stderr_of(&run);
        let reason = run.trim().lines().last().unwrap();
        let plan = convert(name, &output, &[options, &["--dry-run"]].concat());
        if plan.status.success() || !stdout_of(&plan).contains(reason) {
            wrong.push(format!("{}\nrun: {reason}", stdout_of(&plan)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_dry_run_to_audio_accepts_what_the_run_converts() {
    let dir = tempfile::tempdir().unwrap();
    for (name, target) in [
        ("mp4-h264-flac.mp4", "a.wav"),
        ("mp4-h264-aac.mp4", "b.m4a"),
        ("webm-vp8-vorbis.webm", "c.flac"),
        ("mkv-h264-two-aac-subtitle.mkv", "d.m4a"),
    ] {
        let output = dir.path().join(target);
        let plan = convert(name, &output, &["--dry-run"]);
        assert!(plan.status.success(), "{name}: {}", stderr_of(&plan));
        assert!(!output.exists());
        let run = convert(name, &output, &[]);
        assert!(run.status.success(), "{name}: {}", stderr_of(&run));
    }
}

fn patched(dir: &Path, name: &str, marker: &[u8], skip: usize, bytes: &[u8]) -> PathBuf {
    let mut film = std::fs::read(core_fixture("video/mkv-h264-flac.mkv")).unwrap();
    let at = film
        .windows(marker.len())
        .position(|window| window == marker)
        .unwrap()
        + skip;
    film[at..at + bytes.len()].copy_from_slice(bytes);
    let path = dir.join(name);
    std::fs::write(&path, film).unwrap();
    path
}

#[test]
fn a_dry_run_to_audio_reads_the_channels_the_limits_and_the_suffix() {
    let dir = tempfile::tempdir().unwrap();
    let surround = patched(dir.path(), "surround.mkv", b"fLaC", 20, &[0x0A]);
    let day = patched(
        dir.path(),
        "day.mkv",
        &[0x44, 0x89, 0x88],
        3,
        &1e8_f64.to_be_bytes(),
    );
    let plain = core_fixture("video/mkv-h264-flac.mkv");
    let alac = core_fixture("video/mov-mpeg4-alac.mov");
    let vorbis = core_fixture("video/webm-vp8-vorbis.webm");
    let mp3 = core_fixture("video/mp4-mpeg2-mp3.mp4");
    let mut wrong = Vec::new();
    for (input, target, options, expected) in [
        (
            &surround,
            "a.wav",
            &["--channels", "2"][..],
            "6 channels into 2",
        ),
        (&day, "a.flac", &[], "longer than"),
        (&day, "a.wav", &[], "longer than"),
        (&plain, "a.wav.gz", &[], "gz"),
        (&alac, "a.wav", &["--channels", "3"], "into 3"),
        (&vorbis, "a.wav", &["--channels", "3"], "into 3"),
        (&mp3, "a.wav", &["--channels", "3"], "into 3"),
    ] {
        let output = dir.path().join(target);
        let run = stderr_of(&convert_file(input, &output, options));
        let reason = run.trim().lines().last().unwrap();
        assert!(reason.contains(expected), "{reason}");
        let plan = convert_file(input, &output, &[options, &["--dry-run"]].concat());
        if plan.status.success() || !stdout_of(&plan).contains(reason) {
            wrong.push(format!("{}\nrun: {reason}", stdout_of(&plan)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn surround_vorbis_is_refused_alike_by_the_plan_and_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let mut film = std::fs::read(core_fixture("video/webm-vp8-vorbis.webm")).unwrap();
    let ident = film
        .windows(7)
        .position(|window| window == b"\x01vorbis")
        .unwrap();
    film[ident + 11] = 6;
    let input = dir.path().join("surround.webm");
    std::fs::write(&input, film).unwrap();
    let output = dir.path().join("a.wav");

    let run = stderr_of(&convert_file(&input, &output, &[]));
    let plan = convert_file(&input, &output, &["--dry-run"]);

    let reason = run.trim().lines().last().unwrap();
    assert!(reason.contains("mono and stereo Vorbis only"), "{reason}");
    assert!(stdout_of(&plan).contains(reason), "{}", stdout_of(&plan));
}

fn with_a_mapped_tag(dir: &Path, name: &str) -> PathBuf {
    let mut film = std::fs::read(core_fixture(&format!("video/{name}"))).unwrap();
    for (from, to) in [
        (&b"ENCODER"[..], &b"COMMENT"[..]),
        (b"\xa9too", b"\xa9nam"),
        (b"\xa9swr", b"\xa9nam"),
    ] {
        for at in 0..film.len() - from.len() {
            if film[at..].starts_with(from) {
                film[at..at + to.len()].copy_from_slice(to);
            }
        }
    }
    let path = dir.join(name);
    std::fs::write(&path, film).unwrap();
    path
}

#[test]
fn a_dry_run_to_audio_refuses_the_losses_of_the_sound_the_run_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let mut wrong = Vec::new();
    for (name, target, options, kind) in [
        (
            "mp4-h264-flac.mp4",
            "a.wav",
            &["--sample-rate", "8000"][..],
            "audioResampled",
        ),
        (
            "mov-mpeg4-alac.mov",
            "a.flac",
            &["--sample-rate", "8000"],
            "audioResampled",
        ),
        (
            "mp4-h264-flac.mp4",
            "a.au",
            &["--au-encoding", "mulaw"],
            "audioLossyEncode",
        ),
        ("webm-vp8-vorbis.webm", "a.m4a", &[], ""),
        ("mp4-mpeg2-mp3.mp4", "a.flac", &[], ""),
        ("mp4-h264-flac.mp4", "b.wav", &[], ""),
        ("mov-mpeg4-alac.mov", "b.flac", &[], ""),
    ] {
        let input = with_a_mapped_tag(dir.path(), name);
        let output = dir.path().join(target);
        let options = [options, &["--fail-on-loss"]].concat();
        let plan = convert_file(&input, &output, &[&options[..], &["--dry-run"]].concat());
        let run = convert_file(&input, &output, &options);
        let failure = stderr_of(&run);
        assert_eq!(run.status.success(), kind.is_empty(), "{name}: {failure}");
        assert!(failure.contains(kind), "{name}: {failure}");
        let reason = failure.trim().lines().last().unwrap_or_default();
        let shown = stdout_of(&plan);
        if plan.status.success() != run.status.success()
            || !(kind.is_empty() || shown.contains(reason))
        {
            wrong.push(format!("{shown}\nrun: {reason}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
