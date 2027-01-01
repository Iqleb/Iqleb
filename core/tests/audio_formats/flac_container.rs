use iqleb_core::OutputFormat;

use super::support::{
    flac_audio_start, flac_blocks, flac_options, flac_streaminfo, parse_wav, run, run_with, signal,
    wav, Depth,
};
use crate::audio_hostile::support::flac_with_blocks;

fn flac_of(
    dir: &std::path::Path,
    depth: Depth,
    channels: u16,
    frames: usize,
) -> (std::path::PathBuf, Vec<u8>) {
    let data = signal(depth, usize::from(channels), frames);
    let input = dir.join("src.wav");
    std::fs::write(&input, wav(44_100, channels, depth, &data)).unwrap();
    let flac = dir.join("src.flac");
    run(&input, &flac, OutputFormat::Flac).unwrap();
    (flac, data)
}

#[test]
fn streaminfo_states_rate_channels_depth_and_length() {
    let dir = tempfile::tempdir().unwrap();
    for (depth, channels, bits) in [
        (Depth::U8, 1, 8),
        (Depth::S16, 2, 16),
        (Depth::S24, 6, 24),
        (Depth::S32, 2, 32),
    ] {
        let (flac, _) = flac_of(dir.path(), depth, channels, 5_000);
        let bytes = std::fs::read(&flac).unwrap();
        assert_eq!(flac_streaminfo(&bytes), (44_100, channels, bits, 5_000));
        assert_eq!(flac_blocks(&bytes)[0].1.len(), 34);
        assert!(flac_blocks(&bytes)[0].1[18..34]
            .iter()
            .any(|byte| *byte != 0));
    }
}

#[test]
fn a_flipped_sample_byte_fails_the_frame_checksum_and_publishes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (flac, _) = flac_of(dir.path(), Depth::S16, 2, 9_000);
    let mut bytes = std::fs::read(&flac).unwrap();
    let at = flac_audio_start(&bytes) + 200;
    bytes[at] ^= 0x10;
    std::fs::write(&flac, bytes).unwrap();
    let output = dir.path().join("out.wav");
    let error = run(&flac, &output, OutputFormat::Wav).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
    assert!(error.to_string().contains("checksum"), "{error}");
    assert!(!output.exists());
}

#[test]
fn a_flipped_header_byte_fails_the_header_checksum() {
    let dir = tempfile::tempdir().unwrap();
    let (flac, _) = flac_of(dir.path(), Depth::S16, 2, 5_000);
    let mut bytes = std::fs::read(&flac).unwrap();
    let at = flac_audio_start(&bytes) + 3;
    bytes[at] ^= 0x01;
    std::fs::write(&flac, bytes).unwrap();
    let error = run(&flac, &dir.path().join("out.wav"), OutputFormat::Wav).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
}

#[test]
fn a_wrong_md5_signature_is_reported_and_nothing_is_published() {
    let dir = tempfile::tempdir().unwrap();
    let (flac, _) = flac_of(dir.path(), Depth::S24, 2, 6_000);
    let mut bytes = std::fs::read(&flac).unwrap();
    bytes[8 + 18 + 2] ^= 0xFF;
    std::fs::write(&flac, bytes).unwrap();
    let output = dir.path().join("out.wav");
    let error = run(&flac, &output, OutputFormat::Wav).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
    assert!(error.to_string().contains("MD5"), "{error}");
    assert!(!output.exists());
}

#[test]
fn an_all_zero_md5_and_unknown_length_still_decode() {
    let dir = tempfile::tempdir().unwrap();
    let (flac, data) = flac_of(dir.path(), Depth::S16, 2, 6_000);
    let mut bytes = std::fs::read(&flac).unwrap();
    bytes[8 + 18..8 + 34].fill(0);
    let packed = u64::from_be_bytes(bytes[8 + 10..8 + 18].try_into().unwrap()) & !((1 << 36) - 1);
    bytes[8 + 10..8 + 18].copy_from_slice(&packed.to_be_bytes());
    std::fs::write(&flac, bytes).unwrap();
    let output = dir.path().join("out.wav");
    run(&flac, &output, OutputFormat::Wav).unwrap();
    assert_eq!(parse_wav(&std::fs::read(&output).unwrap()).data, data);
}

#[test]
fn a_truncated_flac_is_refused_and_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (flac, _) = flac_of(dir.path(), Depth::S16, 2, 9_000);
    let mut bytes = std::fs::read(&flac).unwrap();
    bytes.truncate(bytes.len() - bytes.len() / 3);
    std::fs::write(&flac, bytes).unwrap();
    let output = dir.path().join("out.wav");
    let error = run(&flac, &output, OutputFormat::Wav).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
    assert!(!output.exists());
    assert_eq!(super::support::names(dir.path()), ["src.flac", "src.wav"]);
}

#[test]
fn frames_that_stop_early_are_refused_against_the_declared_length() {
    let dir = tempfile::tempdir().unwrap();
    let (flac, _) = flac_of(dir.path(), Depth::S16, 1, 9_000);
    let mut bytes = std::fs::read(&flac).unwrap();
    let packed = u64::from_be_bytes(bytes[8 + 10..8 + 18].try_into().unwrap()) + 100;
    bytes[8 + 10..8 + 18].copy_from_slice(&packed.to_be_bytes());
    std::fs::write(&flac, bytes).unwrap();
    let error = run(&flac, &dir.path().join("out.wav"), OutputFormat::Wav).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
    assert!(error.to_string().contains("declares"), "{error}");
}

#[test]
fn an_id3v2_tag_before_the_marker_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let (flac, data) = flac_of(dir.path(), Depth::S16, 2, 3_000);
    let mut bytes = b"ID3\x04\x00\x00\x00\x00\x00\x05".to_vec();
    bytes.extend([0; 5]);
    bytes.extend(std::fs::read(&flac).unwrap());
    std::fs::write(&flac, bytes).unwrap();
    let output = dir.path().join("out.wav");
    run(&flac, &output, OutputFormat::Wav).unwrap();
    assert_eq!(parse_wav(&std::fs::read(&output).unwrap()).data, data);
}

pub(super) fn with_jpeg_cover(flac: &[u8], cover: &[u8]) -> Vec<u8> {
    let mut picture = 3_u32.to_be_bytes().to_vec();
    picture.extend(10_u32.to_be_bytes());
    picture.extend(b"image/jpeg");
    picture.extend(0_u32.to_be_bytes());
    picture.extend([0; 16]);
    picture.extend((cover.len() as u32).to_be_bytes());
    picture.extend(cover);
    let mut blocks = flac_blocks(flac).split_off(1);
    blocks.push((6, picture));
    flac_with_blocks(flac, &blocks)
}

#[test]
fn a_cover_picture_survives_flac_to_flac_and_is_reported_when_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let (flac, data) = flac_of(dir.path(), Depth::S16, 2, 3_000);
    let bytes = std::fs::read(&flac).unwrap();
    let cover: Vec<u8> = (0..1_000_u32).map(|index| (index % 251) as u8).collect();
    let covered = dir.path().join("covered.flac");
    std::fs::write(&covered, with_jpeg_cover(&bytes, &cover)).unwrap();

    let again = dir.path().join("again.flac");
    run_with(&covered, &again, &flac_options(5)).unwrap();
    let blocks = flac_blocks(&std::fs::read(&again).unwrap());
    let kept = blocks
        .iter()
        .find(|(kind, _)| *kind == 6)
        .expect("a picture block");
    assert_eq!(&kept.1[8..18], b"image/jpeg");
    assert!(kept.1.ends_with(&cover));

    let wav_out = dir.path().join("out.wav");
    let report = run(&covered, &wav_out, OutputFormat::Wav).unwrap();
    assert_eq!(parse_wav(&std::fs::read(&wav_out).unwrap()).data, data);
    assert!(
        report.notes.iter().any(|note| note.contains("cover art")),
        "{:?}",
        report.notes
    );
    assert_eq!(report.note_details[0].kind.code(), "audioTagsDropped");
}

#[test]
fn flac_encoding_compresses_tonal_audio_and_never_inflates_noise_by_much() {
    let dir = tempfile::tempdir().unwrap();
    let (flac, data) = flac_of(dir.path(), Depth::S16, 2, 40_000);
    let size = std::fs::metadata(&flac).unwrap().len();
    assert!(size < data.len() as u64 * 3 / 4, "{size} of {}", data.len());

    let mut state = 12_345_u64;
    let noise: Vec<u8> = (0..160_000)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (state >> 56) as u8
        })
        .collect();
    let input = dir.path().join("noise.wav");
    std::fs::write(&input, wav(44_100, 2, Depth::S16, &noise)).unwrap();
    let noisy = dir.path().join("noise.flac");
    run(&input, &noisy, OutputFormat::Flac).unwrap();
    assert!(std::fs::metadata(&noisy).unwrap().len() < noise.len() as u64 * 21 / 20);
    let back = dir.path().join("noise-back.wav");
    run(&noisy, &back, OutputFormat::Wav).unwrap();
    assert_eq!(parse_wav(&std::fs::read(&back).unwrap()).data, noise);
}

#[test]
fn eight_bit_and_wasted_bit_samples_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let mut data = Vec::new();
    for frame in 0..6_000_i32 {
        let value = ((frame * 37) % 2_000 - 1_000) * 16;
        data.extend((value as i16).to_le_bytes());
    }
    let input = dir.path().join("a.wav");
    std::fs::write(&input, wav(44_100, 1, Depth::S16, &data)).unwrap();
    let (flac, back) = (dir.path().join("a.flac"), dir.path().join("b.wav"));
    run(&input, &flac, OutputFormat::Flac).unwrap();
    run(&flac, &back, OutputFormat::Wav).unwrap();
    assert_eq!(parse_wav(&std::fs::read(&back).unwrap()).data, data);
}

fn crc8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0_u8, |mut crc, byte| {
        crc ^= byte;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x07
            } else {
                crc << 1
            };
        }
        crc
    })
}

fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0_u16, |mut crc, byte| {
        crc ^= u16::from(*byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x8005
            } else {
                crc << 1
            };
        }
        crc
    })
}

fn verbatim_flac(bps: u32, rate: u32, channels: &[Vec<i32>]) -> Vec<u8> {
    let frames = channels[0].len() as u64;
    let mut out = b"fLaC".to_vec();
    out.extend([0x80, 0, 0, 34]);
    out.extend((frames as u16).to_be_bytes());
    out.extend((frames as u16).to_be_bytes());
    out.extend([0; 6]);
    let packed = u64::from(rate) << 44
        | (channels.len() as u64 - 1) << 41
        | u64::from(bps - 1) << 36
        | frames;
    out.extend(packed.to_be_bytes());
    out.extend([0; 16]);
    let size_code = match bps {
        8 => 1,
        12 => 2,
        16 => 4,
        20 => 5,
        24 => 6,
        _ => 7,
    };
    let mut frame = vec![
        0xFF,
        0xF8,
        0x70,
        ((channels.len() - 1) as u8) << 4 | size_code << 1,
    ];
    frame.push(0);
    frame.extend(((frames - 1) as u16).to_be_bytes());
    frame.push(crc8(&frame));
    let mut bits: Vec<bool> = Vec::new();
    for channel in channels {
        bits.extend([false, false, false, false, false, false, true, false]);
        for sample in channel {
            for shift in (0..bps).rev() {
                bits.push((*sample as u32 >> shift) & 1 == 1);
            }
        }
    }
    while !bits.len().is_multiple_of(8) {
        bits.push(false);
    }
    frame.extend(
        bits.chunks(8)
            .map(|byte| byte.iter().fold(0_u8, |acc, bit| acc << 1 | u8::from(*bit))),
    );
    frame.extend(crc16(&frame).to_be_bytes());
    out.extend(frame);
    out
}

#[test]
fn twelve_and_twenty_bit_flac_are_read_left_justified_in_the_next_container() {
    let dir = tempfile::tempdir().unwrap();
    for (bps, depth_bytes) in [(12_u32, 2_usize), (20, 3)] {
        let limit = 1_i32 << (bps - 1);
        let left: Vec<i32> = (0..64).map(|i| (i * 977 % (2 * limit)) - limit).collect();
        let right: Vec<i32> = left.iter().rev().copied().collect();
        let input = dir.path().join("a.flac");
        std::fs::write(
            &input,
            verbatim_flac(bps, 44_100, &[left.clone(), right.clone()]),
        )
        .unwrap();
        let wav_out = dir.path().join("a.wav");
        run(&input, &wav_out, OutputFormat::Wav).unwrap();
        let parts = parse_wav(&std::fs::read(&wav_out).unwrap());
        let shift = depth_bytes as u32 * 8 - bps;
        let expected: Vec<u8> = left
            .iter()
            .zip(&right)
            .flat_map(|(l, r)| [l, r])
            .flat_map(|sample| (sample << shift).to_le_bytes()[..depth_bytes].to_vec())
            .collect();
        assert_eq!(parts.data, expected, "{bps} bits");
        assert_eq!(usize::from(parts.bits), depth_bytes * 8);
        let again = dir.path().join("again.flac");
        run(&wav_out, &again, OutputFormat::Flac).unwrap();
        let back = dir.path().join("back.wav");
        run(&again, &back, OutputFormat::Wav).unwrap();
        assert_eq!(parse_wav(&std::fs::read(&back).unwrap()).data, expected);
        assert_eq!(
            super::support::flac_streaminfo(&std::fs::read(&input).unwrap()).2,
            bps as u16
        );
    }
}
