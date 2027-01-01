use iqleb_core::{default_output_format, inspect, Family, InputFormat, OutputFormat};

use super::support::*;

fn assert_fixture(
    name: &str,
    channels: usize,
    frames: usize,
    bits: u32,
    signal: fn(i64, i64, u32) -> i64,
) {
    let expected = pcm_bytes(&frames_of(channels, frames, bits, signal), bits);
    assert_eq!(decode_to_wav(&fixture(name)).unwrap(), expected, "{name}");
}

#[test]
fn ffmpeg_alac_files_decode_to_exactly_their_source_samples() {
    assert_fixture("stereo16", 2, 10_000, 16, fixture_sample);
    assert_fixture("mono24", 1, 5_000, 24, fixture_sample);
    assert_fixture("surround16", 6, 4_500, 16, fixture_sample);
    assert_fixture("octo16", 8, 3_000, 16, fixture_sample);
    assert_fixture("noise16", 2, 2_000, 16, full_scale);
    assert_fixture("stereo24", 2, 6_000, 24, fixture_sample);
    assert_fixture("gaps16", 2, 9_000, 16, |frame, channel, bits| {
        if (1_000..5_000).contains(&frame) || frame >= 7_000 {
            0
        } else {
            fixture_sample(frame, channel, bits)
        }
    });
}

#[test]
fn every_lossless_target_receives_the_same_samples() {
    let dir = tempfile::tempdir().unwrap();
    let expected = pcm_bytes(&frames_of(2, 10_000, 16, fixture_sample), 16);
    let flac = dir.path().join("a.flac");
    run(&fixture("stereo16"), &flac, OutputFormat::Flac).unwrap();
    let back = dir.path().join("b.wav");
    run(&flac, &back, OutputFormat::Wav).unwrap();
    assert_eq!(parse_wav(&std::fs::read(&back).unwrap()).data, expected);
    let aiff = dir.path().join("a.aiff");
    let report = run(&fixture("stereo16"), &aiff, OutputFormat::Aiff).unwrap();
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    let back = dir.path().join("c.wav");
    run(&aiff, &back, OutputFormat::Wav).unwrap();
    assert_eq!(parse_wav(&std::fs::read(&back).unwrap()).data, expected);
}

#[test]
fn itunes_tags_and_cover_art_reach_flac() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.flac");
    run(&fixture("tagged"), &output, OutputFormat::Flac).unwrap();
    let bytes = std::fs::read(&output).unwrap();
    let blocks = flac_blocks(&bytes);
    let comments = vorbis_entries(&blocks.iter().find(|(kind, _)| *kind == 4).unwrap().1);
    for expected in [
        "TITLE=Tést title",
        "ARTIST=An artist",
        "ALBUM=An album",
        "ALBUMARTIST=Album artist",
        "TRACKNUMBER=3",
        "TRACKTOTAL=12",
        "DISCNUMBER=1",
        "DISCTOTAL=2",
        "DATE=2011",
        "GENRE=Ambient",
        "COMMENT=A comment",
    ] {
        assert!(
            comments.iter().any(|entry| entry == expected),
            "{expected} in {comments:?}"
        );
    }
    let picture = &blocks.iter().find(|(kind, _)| *kind == 6).unwrap().1;
    assert!(picture.windows(9).any(|window| window == b"image/png"));
    assert!(picture
        .windows(8)
        .any(|window| window == b"\x89PNG\r\n\x1a\n"));
}

#[test]
fn tags_wav_cannot_hold_are_reported_as_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let report = run(
        &fixture("tagged"),
        &dir.path().join("out.wav"),
        OutputFormat::Wav,
    )
    .unwrap();
    assert_eq!(report.note_details.len(), 1, "{:?}", report.notes);
    assert_eq!(report.note_details[0].kind.code(), "audioTagsDropped");
    assert_eq!(
        report.notes[0],
        "3 tag fields cannot be stored in RIFF INFO chunks and were left out: album artist, disc, cover art."
    );
}

#[test]
fn inspecting_an_m4a_reports_alac_without_decoding() {
    let info = inspect(&fixture("tagged"), None).unwrap();
    assert_eq!(info.format, InputFormat::M4a);
    assert_eq!(info.family, Family::Audio);
    let audio = info.audio.unwrap();
    assert_eq!(
        (audio.container.as_str(), audio.codec.as_str()),
        ("M4A", "ALAC")
    );
    assert!(!audio.lossy);
    assert_eq!(audio.duration_seconds, Some(3_000.0 / 44_100.0));
    assert_eq!(
        (audio.sample_rate, audio.channels, audio.bit_depth),
        (44_100, 2, Some(16))
    );
    assert_eq!(audio.tag_count, 10);
}

#[test]
fn an_m4a_converts_to_flac_by_default() {
    assert_eq!(default_output_format(InputFormat::M4a), OutputFormat::Flac);
}

#[test]
fn an_aac_lc_file_is_refused_by_name_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.wav");
    let error = run(&fixture("aac-lc"), &output, OutputFormat::Wav).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
    let text = error.to_string();
    assert!(
        text.contains("AAC-LC audio") && text.contains("patent pool"),
        "{text}"
    );
    assert!(!output.exists());
}
