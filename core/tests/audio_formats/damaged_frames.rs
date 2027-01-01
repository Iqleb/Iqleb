use std::path::{Path, PathBuf};

use iqleb_core::audio::{open_mp3, PcmDecoder};
use iqleb_core::{ConvertOptions, OutputFormat};

use super::support::{mp3_fixture, names, run, run_with};

fn frame_starts(bytes: &[u8]) -> Vec<usize> {
    let mut at = bytes
        .windows(2)
        .position(|pair| pair == [0xFF, 0xFB])
        .unwrap();
    let mut starts = Vec::new();
    while at + 4 <= bytes.len() && bytes[at] == 0xFF {
        starts.push(at);
        at += 144_000 * 128 / 44_100 + usize::from(bytes[at + 2] >> 1 & 1);
    }
    starts
}

fn with_junk_before_frames(frames: &[usize]) -> Vec<u8> {
    let bytes = mp3_fixture("cbr_stereo.mp3");
    let starts = frame_starts(&bytes);
    let mut out = Vec::new();
    let mut from = 0;
    for frame in frames {
        out.extend(&bytes[from..starts[*frame]]);
        out.extend([0x00, 0xFF, 0x13, 0x77, 0x10]);
        from = starts[*frame];
    }
    out.extend(&bytes[from..]);
    out
}

fn damaged_input(dir: &Path) -> PathBuf {
    let input = dir.join("damaged.mp3");
    std::fs::write(&input, with_junk_before_frames(&[8, 14])).unwrap();
    input
}

pub(super) fn damaged_frames_in(input: &Path) -> u64 {
    let mut decoder = open_mp3(input).unwrap();
    while decoder.next_chunk(4096).unwrap().is_some() {}
    decoder.damaged_frames()
}

#[test]
fn damaged_frames_convert_to_wav_with_a_loss_note_carrying_the_count() {
    let dir = tempfile::tempdir().unwrap();
    let input = damaged_input(dir.path());
    assert_eq!(damaged_frames_in(&input), 2);
    let wav = dir.path().join("out.wav");
    let report = run(&input, &wav, OutputFormat::Wav).unwrap();
    let detail = report
        .note_details
        .iter()
        .find(|detail| detail.kind.code() == "audioFramesSkipped")
        .expect("the damaged frames are reported");
    assert_eq!(detail.count, Some(2));
    assert!(detail.kind.is_loss());
    assert!(
        report
            .notes
            .iter()
            .any(|note| note
                == "2 damaged frames of the source were skipped or replaced with silence."),
        "{:?}",
        report.notes
    );
    assert!(wav.exists());
}

#[test]
fn an_undamaged_mp3_converts_without_the_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("clean.mp3");
    std::fs::write(&input, mp3_fixture("cbr_stereo.mp3")).unwrap();
    let report = run(&input, &dir.path().join("out.wav"), OutputFormat::Wav).unwrap();
    assert!(report
        .note_details
        .iter()
        .all(|detail| detail.kind.code() != "audioFramesSkipped"));
}

#[test]
fn a_single_damaged_frame_is_worded_in_the_singular() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("one.mp3");
    std::fs::write(&input, with_junk_before_frames(&[8])).unwrap();
    let report = run(&input, &dir.path().join("out.wav"), OutputFormat::Wav).unwrap();
    assert!(
        report
            .notes
            .iter()
            .any(|note| note
                == "1 damaged frame of the source was skipped or replaced with silence."),
        "{:?}",
        report.notes
    );
}

#[test]
fn fail_on_loss_discards_the_staged_output_and_names_the_kind_and_count() {
    let dir = tempfile::tempdir().unwrap();
    let input = damaged_input(dir.path());
    let wav = dir.path().join("out.wav");
    let options = ConvertOptions {
        to: OutputFormat::Wav,
        fail_on_loss: true,
        ..ConvertOptions::default()
    };
    let error = run_with(&input, &wav, &options).unwrap_err();
    assert_eq!(error.kind(), "fidelity-loss");
    assert!(
        error.to_string().contains("(audioFramesSkipped: 2)"),
        "{error}"
    );
    assert!(!wav.exists());
    assert_eq!(names(dir.path()), ["damaged.mp3"]);
}

#[test]
fn fail_on_loss_leaves_an_existing_destination_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let input = damaged_input(dir.path());
    let wav = dir.path().join("out.wav");
    std::fs::write(&wav, b"previous").unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Wav,
        fail_on_loss: true,
        ..ConvertOptions::default()
    };
    assert!(run_with(&input, &wav, &options).is_err());
    assert_eq!(std::fs::read(&wav).unwrap(), b"previous");
    assert_eq!(names(dir.path()), ["damaged.mp3", "out.wav"]);
}

#[test]
fn fail_on_loss_accepts_an_undamaged_mp3() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("clean.mp3");
    std::fs::write(&input, mp3_fixture("cbr_stereo.mp3")).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Wav,
        fail_on_loss: true,
        ..ConvertOptions::default()
    };
    run_with(&input, &dir.path().join("out.wav"), &options).unwrap();
}
