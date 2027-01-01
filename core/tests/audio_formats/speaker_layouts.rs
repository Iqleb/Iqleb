use std::path::{Path, PathBuf};

use iqleb_core::{ConvertReport, OutputFormat};

use super::support::{options, parse_wav, run, run_with, signal, wav_from_fmt, Depth};
use super::wav_container::extensible;

const OUTSIDE: [(u16, u32); 10] = [
    (2, 0x600),
    (3, 0xB),
    (3, 0x103),
    (4, 0xF),
    (5, 0x10F),
    (5, 0x607),
    (6, 0x60F),
    (6, 0x707),
    (6, 0x137),
    (8, 0x6CF),
];
const TEN: (u16, u32) = (10, 0x2_D03F);
const FRAMES: usize = 2_000;

fn wav(dir: &Path, channels: u16, mask: u32) -> PathBuf {
    let input = dir.join("in.wav");
    let data = signal(Depth::S16, usize::from(channels), FRAMES);
    std::fs::write(
        &input,
        wav_from_fmt(&extensible(48_000, channels, 16, mask, 1), &[], &data),
    )
    .unwrap();
    input
}

fn wav_mask(path: &Path) -> Option<u32> {
    let bytes = std::fs::read(path).unwrap();
    let at = bytes.windows(4).position(|id| id == b"fmt ").unwrap() + 8;
    (bytes[at..at + 2] == [0xFE, 0xFF])
        .then(|| u32::from_le_bytes(bytes[at + 20..at + 24].try_into().unwrap()))
}

fn moved(report: &ConvertReport) -> bool {
    report
        .note_details
        .iter()
        .any(|detail| detail.kind.code() == "audioSpeakersMoved")
}

fn assert_reported(source: &Path, to: OutputFormat, what: &str) {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join(format!("out.{}", to.extension()));
    assert!(
        moved(&run(source, &output, to).unwrap()),
        "{what} to {to:?}"
    );

    let refused = dir.path().join(format!("strict.{}", to.extension()));
    let mut strict = options(to);
    strict.fail_on_loss = true;
    let error = run_with(source, &refused, &strict).expect_err(what);
    assert!(
        error.to_string().contains("audioSpeakersMoved"),
        "{what} to {to:?}: {error}"
    );
    assert!(!refused.exists(), "{what} to {to:?}");
}

#[test]
fn a_wav_output_with_another_rate_keeps_a_mask_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    for (channels, mask) in OUTSIDE.into_iter().chain([TEN]) {
        let output = dir.path().join("out.wav");
        let mut slower = options(OutputFormat::Wav);
        slower.audio.sample_rate = Some(24_000);
        let report = run_with(&wav(dir.path(), channels, mask), &output, &slower).unwrap();
        assert_eq!(wav_mask(&output), Some(mask), "{channels}, {mask:#x}");
        assert!(!moved(&report), "{channels}, {mask:#x}");
    }
}

#[test]
fn flac_keeps_a_mask_of_its_own_and_gives_it_back() {
    let dir = tempfile::tempdir().unwrap();
    for (channels, mask) in OUTSIDE {
        let input = wav(dir.path(), channels, mask);
        let (flac, back) = (dir.path().join("a.flac"), dir.path().join("b.wav"));
        assert!(!moved(&run(&input, &flac, OutputFormat::Flac).unwrap()));
        run(&flac, &back, OutputFormat::Wav).unwrap();
        assert_eq!(wav_mask(&back), Some(mask), "{channels}, {mask:#x}");
        assert_eq!(
            parse_wav(&std::fs::read(&back).unwrap()).data,
            parse_wav(&std::fs::read(&input).unwrap()).data
        );
    }
}

#[test]
fn an_output_that_names_no_speakers_reports_a_mask_it_cannot_hold() {
    let dir = tempfile::tempdir().unwrap();
    for (channels, mask) in [(6, 0x60F), (6, 0x707), (4, 0x107), (8, 0xFF), TEN] {
        let input = wav(dir.path(), channels, mask);
        for to in [OutputFormat::Aiff, OutputFormat::Au, OutputFormat::Caf] {
            assert_reported(&input, to, &format!("{channels}, {mask:#x}"));
        }
    }
    for (channels, mask) in [(1, 0x8), (2, 0x600), (3, 0x103), (5, 0x10F), (6, 0x707)] {
        let input = wav(dir.path(), channels, mask);
        assert_reported(&input, OutputFormat::M4a, &format!("{channels}, {mask:#x}"));
    }
}

#[test]
fn a_mask_that_an_output_means_by_the_channel_count_raises_no_note() {
    let dir = tempfile::tempdir().unwrap();
    for (channels, mask) in [
        (1, 0x1),
        (1, 0x4),
        (2, 0x3),
        (3, 0x7),
        (4, 0x33),
        (5, 0x37),
        (6, 0),
        (6, 0x3),
        (6, 0x3F),
        (7, 0x13F),
        (7, 0x70F),
        (8, 0x63F),
    ] {
        let input = wav(dir.path(), channels, mask);
        for to in [OutputFormat::Aiff, OutputFormat::Au, OutputFormat::Caf] {
            let output = dir.path().join(format!("out.{}", to.extension()));
            let report = run(&input, &output, to).unwrap();
            assert!(!moved(&report), "{channels}, {mask:#x} to {to:?}");
            std::fs::remove_file(output).unwrap();
        }
    }
    for (channels, mask) in [(4, 0x107), (8, 0xFF), (6, 0x3F)] {
        let output = dir.path().join("out.m4a");
        let report = run(&wav(dir.path(), channels, mask), &output, OutputFormat::M4a).unwrap();
        assert!(!moved(&report), "{channels}, {mask:#x}");
        std::fs::remove_file(output).unwrap();
    }
}

#[test]
fn m4a_refuses_by_name_the_counts_it_has_no_second_layout_for() {
    let dir = tempfile::tempdir().unwrap();
    for (channels, mask) in [(4, 0xF), (7, 0x637), (8, 0x6CF)] {
        let output = dir.path().join("out.m4a");
        let mut strict = options(OutputFormat::M4a);
        strict.fail_on_loss = true;
        let error = run_with(&wav(dir.path(), channels, mask), &output, &strict).unwrap_err();
        assert!(error.to_string().contains("ALAC"), "{error}");
    }
}

#[test]
fn a_video_with_a_six_zero_sound_track_keeps_its_speakers_or_says_so() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/six-zero/six.mkv");
    let dir = tempfile::tempdir().unwrap();
    let flac = dir.path().join("a.flac");
    for (name, from, to) in [
        ("a.flac", &source, OutputFormat::Flac),
        ("b.wav", &source, OutputFormat::Wav),
        ("c.wav", &flac, OutputFormat::Wav),
    ] {
        let output = dir.path().join(name);
        assert!(!moved(&run(from, &output, to).unwrap()), "{name}");
        if to == OutputFormat::Wav {
            assert_eq!(wav_mask(&output), Some(0x707), "{name}");
        }
    }
    let m4a = dir.path().join("d.m4a");
    assert!(moved(&run(&source, &m4a, OutputFormat::M4a).unwrap()));
}
