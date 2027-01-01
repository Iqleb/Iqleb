use iqleb_core::video::{open_demuxer, Demuxer, VideoLimits};
use iqleb_core::OutputFormat;

use super::support::*;
use crate::common::options::options_for;

fn riff_duration_seconds(path: &std::path::Path) -> f64 {
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[..4], b"RIFF");
    let (mut at, mut rate, mut block) = (12, 0, 0);
    loop {
        let length = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap());
        match &bytes[at..at + 4] {
            b"fmt " => {
                rate = u32::from_le_bytes(bytes[at + 12..at + 16].try_into().unwrap());
                block = u16::from_le_bytes(bytes[at + 20..at + 22].try_into().unwrap());
            }
            b"data" => return f64::from(length) / f64::from(block) / f64::from(rate),
            _ => {}
        }
        at += 8 + length as usize + length as usize % 2;
    }
}

#[test]
fn flac_is_decoded_to_wav_with_the_source_duration() {
    let done = extract("mkv-h264-flac.mkv", OutputFormat::Wav);
    done.result.unwrap();
    let demuxer = open_demuxer(&fixture("mkv-h264-flac.mkv"), &VideoLimits::default()).unwrap();
    let wanted = demuxer.info().duration_micros.unwrap() as f64 / 1e6;
    let got = riff_duration_seconds(&done.output);
    assert!((got - wanted).abs() < 0.1, "{got} vs {wanted}");
    assert_eq!(std::fs::read_dir(done.dir.path()).unwrap().count(), 1);
}

#[test]
fn flac_is_decoded_and_encoded_to_m4a() {
    extract("mkv-h264-flac.mkv", OutputFormat::M4a)
        .result
        .unwrap();
}

#[test]
fn vorbis_in_webm_is_decoded_to_flac() {
    let done = extract("webm-vp8-vorbis.webm", OutputFormat::Flac);
    done.result.unwrap();
    assert!(std::fs::read(&done.output).unwrap().starts_with(b"fLaC"));
}

#[test]
fn vorbis_in_webm_is_decoded_to_wav() {
    extract("webm-vp8-vorbis.webm", OutputFormat::Wav)
        .result
        .unwrap();
}

#[test]
fn mp3_in_mp4_is_decoded_to_wav() {
    extract("mp4-mpeg2-mp3.mp4", OutputFormat::Wav)
        .result
        .unwrap();
}

#[test]
fn alac_in_mov_is_decoded_to_flac() {
    extract("mov-mpeg4-alac.mov", OutputFormat::Flac)
        .result
        .unwrap();
}

#[test]
fn the_report_says_the_audio_was_re_encoded() {
    let report = extract("webm-vp8-vorbis.webm", OutputFormat::Flac)
        .result
        .unwrap();
    assert!(
        report.notes[0].contains("decoded and encoded again as FLAC"),
        "{:?}",
        report.notes
    );
}

fn extract_with(
    name: &str,
    to: OutputFormat,
    audio: iqleb_core::audio::AudioOptions,
) -> iqleb_core::ConvertReport {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join(format!("out.{}", to.extension()));
    let options = iqleb_core::ConvertOptions {
        to,
        audio,
        ..Default::default()
    };
    iqleb_core::convert(&fixture(name), &output, &options, |_| {}).unwrap()
}

#[test]
fn a_changed_channel_count_turns_a_flac_copy_into_a_re_encode() {
    let report = extract_with(
        "mkv-h264-flac.mkv",
        OutputFormat::Flac,
        iqleb_core::audio::AudioOptions {
            channels: Some(1),
            ..Default::default()
        },
    );
    assert!(
        report.notes[0].contains("decoded and encoded again"),
        "{:?}",
        report.notes
    );
}

#[test]
fn a_flac_level_turns_a_flac_copy_into_a_re_encode() {
    let report = extract_with(
        "mkv-h264-flac.mkv",
        OutputFormat::Flac,
        iqleb_core::audio::AudioOptions {
            flac_level: iqleb_core::audio::FlacLevel::new(8),
            ..Default::default()
        },
    );
    assert!(
        report.notes[0].contains("decoded and encoded again"),
        "{:?}",
        report.notes
    );
}

#[test]
fn a_decode_reports_dropped_metadata_once_and_only_for_the_target() {
    let report = extract("webm-vp8-vorbis.webm", OutputFormat::Flac)
        .result
        .unwrap();
    let dropped: Vec<_> = report
        .notes
        .iter()
        .filter(|note| note.contains("metadata field"))
        .collect();
    assert!(dropped.len() <= 1, "{:?}", report.notes);
    assert!(
        report.notes.iter().all(|note| !note.contains("Ogg")),
        "{:?}",
        report.notes
    );
}

fn reencode_without_replacing(
    output: &std::path::Path,
    progress: impl FnMut(iqleb_core::Progress),
) -> Result<iqleb_core::ConvertReport, iqleb_core::IqlebError> {
    iqleb_core::convert_on_existing(
        &fixture("mkv-h264-flac.mkv"),
        output,
        &options_for(OutputFormat::Wav),
        iqleb_core::OnExisting::Preserve,
        &iqleb_core::ConversionCancellation::new(),
        progress,
    )
}

#[test]
fn a_reencode_that_must_not_replace_still_writes_a_new_output() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.wav");
    reencode_without_replacing(&output, |_| {}).unwrap();
    assert!(std::fs::read(&output).unwrap().starts_with(b"RIFF"));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_reencode_that_must_not_replace_refuses_an_existing_output_and_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.wav");
    std::fs::write(&output, b"kept").unwrap();
    let error = reencode_without_replacing(&output, |_| {}).unwrap_err();
    assert!(error.is_destination_occupied(), "{error}");
    assert_eq!(std::fs::read(&output).unwrap(), b"kept");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

fn staging_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "iqleb-tmp"))
        .collect()
}

#[test]
fn a_reencode_survives_losing_its_released_staging_file_while_encoding() {
    let undisturbed = extract("mkv-h264-flac.mkv", OutputFormat::Wav);
    undisturbed.result.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.wav");
    let mut released = None;
    let mut removed = false;
    reencode_without_replacing(&output, |_| {
        let staging = staging_files(dir.path());
        let released = released.get_or_insert_with(|| {
            assert_eq!(staging.len(), 1);
            staging[0].clone()
        });
        let decoded = std::fs::metadata(&*released).is_ok_and(|file| file.len() > 0);
        if !removed && decoded && staging.len() == 2 {
            std::fs::remove_file(released).unwrap();
            removed = true;
        }
    })
    .unwrap();
    assert!(removed);
    assert_eq!(
        std::fs::read(&output).unwrap(),
        std::fs::read(&undisturbed.output).unwrap()
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}
