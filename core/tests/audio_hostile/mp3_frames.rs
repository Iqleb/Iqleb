use crate::common::cut_file::{assert_cut_is_seen, says_content_is_missing};
use std::path::Path;

use iqleb_core::audio::{open_mp3, PcmDecoder};
use iqleb_core::OutputFormat;

use super::support::*;

const STEREO_FRAME_BYTES: usize = 22_050 * 8;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/mp3")
            .join(name),
    )
    .unwrap()
}

fn decode(bytes: &[u8]) -> (u64, u64, Option<u64>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.mp3");
    std::fs::write(&path, bytes).unwrap();
    let mut decoder = open_mp3(&path).unwrap();
    let mut frames = 0;
    while let Some(chunk) = decoder.next_chunk(1000).unwrap() {
        frames += chunk.frames() as u64;
    }
    (
        frames,
        decoder.damaged_frames(),
        decoder.info().total_frames,
    )
}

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

#[test]
fn junk_between_frames_is_skipped_counted_and_keeps_the_length() {
    let clean = fixture("cbr_stereo.mp3");
    let at = frame_starts(&clean)[8];
    let damaged = [
        &clean[..at],
        &[0x00, 0xFF, 0x13, 0x77, 0x10][..],
        &clean[at..],
    ]
    .concat();
    let (frames, skipped, total) = decode(&damaged);
    assert_eq!(skipped, 1);
    assert_eq!(total, Some(22_050));
    assert_eq!(frames, 22_050);
}

#[test]
fn a_wiped_frame_header_is_counted_and_the_length_stays_within_one_frame() {
    let clean = fixture("cbr_stereo.mp3");
    let mut bytes = clean.clone();
    let at = frame_starts(&clean)[10];
    bytes[at..at + 4].fill(0);
    let (frames, skipped, _) = decode(&bytes);
    assert!(skipped >= 1);
    assert!(22_050 - frames <= 1152, "{frames}");
    let outcome = convert_bytes(&bytes, "mp3", OutputFormat::Wav);
    assert!(outcome.result.is_ok(), "{:?}", outcome.result.err());
}

#[test]
fn corrupt_frame_bodies_still_convert_to_every_target() {
    let mut bytes = fixture("cbr_stereo.mp3");
    let starts = frame_starts(&bytes);
    for start in &starts[3..6] {
        for byte in &mut bytes[start + 40..start + 200] {
            *byte ^= 0xA5;
        }
    }
    for to in [OutputFormat::Wav, OutputFormat::Aiff, OutputFormat::Flac] {
        let outcome = convert_bytes(&bytes, "mp3", to);
        assert_converted_or_refused(&outcome, "mp3", to);
    }
}

#[test]
fn a_sample_rate_change_mid_stream_is_skipped_as_damage() {
    let stereo = fixture("cbr_stereo.mp3");
    let mono = fixture("mono_22k.mp3");
    let mono_audio = &mono[frame_starts(&mono).first().copied().unwrap_or(0)..];
    let at = frame_starts(&stereo)[12];
    let spliced = [&stereo[..at], mono_audio, &stereo[at..]].concat();
    let (frames, skipped, _) = decode(&spliced);
    assert!(skipped >= 1);
    assert_eq!(frames, 22_050);
}

#[test]
fn an_implausible_xing_frame_count_is_ignored() {
    let mut bytes = fixture("cbr_stereo.mp3");
    let at = bytes
        .windows(4)
        .position(|window| window == b"Info")
        .unwrap();
    bytes[at + 8..at + 12].copy_from_slice(&u32::MAX.to_be_bytes());
    let (frames, _, total) = decode(&bytes);
    assert_eq!(total, None);
    assert!(frames >= 22_050);
    let outcome = convert_bytes(&bytes, "mp3", OutputFormat::Flac);
    assert!(outcome.result.is_ok(), "{:?}", outcome.result.err());
}

#[test]
fn a_xing_count_shorter_than_the_stream_ends_the_output_at_the_declared_length() {
    let mut bytes = fixture("cbr_stereo.mp3");
    let at = bytes
        .windows(4)
        .position(|window| window == b"Info")
        .unwrap();
    bytes[at + 8..at + 12].copy_from_slice(&10_u32.to_be_bytes());
    let (frames, _, total) = decode(&bytes);
    assert_eq!(Some(frames), total);
    assert!(frames < 22_050);
}

#[test]
fn files_without_frames_are_refused_and_publish_nothing() {
    for bytes in [
        Vec::new(),
        b"ID3\x04\x00\x00\x00\x00\x00\x00".to_vec(),
        vec![0xFF; 5000],
        (0..20_000_u32)
            .map(|value| (value * 7919 % 251) as u8)
            .collect(),
    ] {
        let outcome = convert_bytes(&bytes, "mp3", OutputFormat::Wav);
        assert_refused(&outcome, "mp3");
    }
}

#[test]
fn every_truncation_converts_or_refuses_cleanly() {
    let bytes = fixture("mpeg25_8k.mp3");
    for len in (0..bytes.len()).step_by(37) {
        let outcome = convert_bytes(&bytes[..len], "mp3", OutputFormat::Wav);
        assert_converted_or_refused(&outcome, "mp3", OutputFormat::Wav);
        let seen = outcome
            .result
            .as_ref()
            .map_or(true, says_content_is_missing);
        assert_cut_is_seen("mp3", &bytes, len, seen);
    }
}

#[test]
fn flipped_bytes_anywhere_convert_or_refuse_cleanly() {
    let clean = fixture("vbr_tagged.mp3");
    let mut state = 0x9E37_79B9_u32;
    for _ in 0..120 {
        let mut bytes = clean.clone();
        for _ in 0..6 {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let at = state as usize % bytes.len();
            bytes[at] ^= (state >> 8) as u8 | 1;
        }
        let outcome = convert_bytes(&bytes, "mp3", OutputFormat::Flac);
        assert_converted_or_refused(&outcome, "mp3", OutputFormat::Flac);
    }
}

#[test]
fn wav_output_holds_exactly_the_trimmed_frames() {
    let outcome = convert_bytes(&fixture("cbr_stereo.mp3"), "mp3", OutputFormat::Wav);
    let parts = parse_wav(&outcome.output.unwrap());
    assert_eq!(parts.data.len(), STEREO_FRAME_BYTES);
}

#[test]
fn a_file_holding_one_audio_frame_decodes_it() {
    let clean = fixture("cbr_stereo.mp3");
    let starts = frame_starts(&clean);
    let (frames, skipped, total) = decode(&clean[starts[1]..starts[2]]);
    assert_eq!((frames, skipped, total), (1152, 0, None));
}

#[test]
fn fewer_bytes_than_a_header_after_the_last_frame_are_not_damage() {
    let bytes = [fixture("no_xing.mp3"), vec![0x00, 0x01]].concat();
    let (frames, skipped, _) = decode(&bytes);
    assert_eq!((frames, skipped), (21 * 1152, 0));
}

#[test]
fn the_working_set_stays_bounded_while_a_whole_file_is_read_in_small_chunks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.mp3");
    std::fs::write(&path, fixture("cbr_stereo.mp3")).unwrap();
    let mut decoder = open_mp3(&path).unwrap();
    let mut peak = 0;
    while decoder.next_chunk(64).unwrap().is_some() {
        peak = peak.max(decoder.working_set_bytes());
    }
    assert!(peak < 200_000, "{peak}");
}

#[test]
fn a_frame_followed_by_a_frame_of_another_rate_does_not_start_the_stream() {
    let stereo = fixture("cbr_stereo.mp3");
    let starts = frame_starts(&stereo);
    let mono = fixture("mono_22k.mp3");
    let first_mono = mono
        .windows(2)
        .position(|pair| pair == [0xFF, 0xF3])
        .unwrap();
    let bytes = [&stereo[starts[1]..starts[2]], &mono[first_mono..]].concat();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.mp3");
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(open_mp3(&path).unwrap().info().spec.sample_rate, 22_050);
}

#[test]
fn a_frame_whose_channel_mode_changes_is_skipped_whole() {
    let mut bytes = fixture("no_xing.mp3");
    let at = frame_starts(&bytes)[10];
    bytes[at + 3] |= 0xC0;
    let (frames, skipped, _) = decode(&bytes);
    assert!(skipped >= 1);
    assert_eq!(frames, 20 * 1152);
}

#[test]
fn layer_one_audio_is_refused_by_name() {
    let bytes = [vec![0xFF, 0xFE, 0x90, 0x00], vec![0; 600]].concat();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.mp3");
    std::fs::write(&path, bytes).unwrap();
    let error = open_mp3(&path).err().unwrap();
    assert!(error.to_string().contains("Layer 1"), "{error}");
}

#[test]
fn a_vbri_header_declares_the_frame_count() {
    let mut bytes = fixture("no_xing.mp3");
    let at = frame_starts(&bytes)[0] + 36;
    bytes[at..at + 4].copy_from_slice(b"VBRI");
    bytes[at + 14..at + 18].copy_from_slice(&10_u32.to_be_bytes());
    let (frames, _, total) = decode(&bytes);
    assert_eq!(total, Some(10 * 1152));
    assert_eq!(frames, 10 * 1152);
}

#[test]
fn a_resync_finds_a_frame_that_straddles_the_scan_block_boundary() {
    let clean = fixture("cbr_stereo.mp3");
    let at = frame_starts(&clean)[8];
    let bytes = [&clean[..at], &vec![0; 65_536][..], &clean[at..]].concat();
    let (frames, skipped, _) = decode(&bytes);
    assert_eq!((frames, skipped), (22_050, 1));
}

#[test]
fn a_frame_count_the_audio_bytes_cannot_hold_is_ignored_even_after_a_large_tag() {
    let clean = fixture("cbr_stereo.mp3");
    let mut audio = clean.clone();
    let at = audio
        .windows(4)
        .position(|window| window == b"Info")
        .unwrap();
    let inflated = (clean.len() / 24 + 50) as u32;
    audio[at + 8..at + 12].copy_from_slice(&inflated.to_be_bytes());
    let size = 200_000_usize;
    let mut tag = b"ID3\x04\x00\x00".to_vec();
    tag.extend([
        (size >> 21) as u8 & 0x7F,
        (size >> 14) as u8 & 0x7F,
        (size >> 7) as u8 & 0x7F,
        size as u8 & 0x7F,
    ]);
    tag.extend(vec![0; size]);
    let (_, _, total) = decode(&[tag, audio].concat());
    assert_eq!(total, None);
}
