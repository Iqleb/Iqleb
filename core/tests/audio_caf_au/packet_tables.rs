use iqleb_core::OutputFormat;

use super::super::audio_m4a::support::{fixture_sample, frames_of, verbatim_packet, Alac};
use super::caf_codecs::vlq;
use super::mp3_payload::{self as mp3, sizes_of, table};
use super::support::*;

const FRAME_LENGTH: u32 = 16;
const FRAMES: usize = 48;

pub(super) fn alac() -> Alac {
    Alac {
        rate: 44_100,
        channels: 2,
        depth: 16,
        frame_length: FRAME_LENGTH,
    }
}

pub(super) fn packets() -> Vec<Vec<u8>> {
    frames_of(2, FRAMES, 16, fixture_sample)
        .chunks(FRAME_LENGTH as usize)
        .map(|part| verbatim_packet(&alac(), part))
        .collect()
}

fn desc(frames_per_packet: u32, bytes_per_packet: u32) -> Vec<u8> {
    caf_desc(
        44_100.0,
        b"alac",
        1,
        bytes_per_packet,
        frames_per_packet,
        2,
        0,
    )
}

fn file(desc: &[u8], pakt: &[u8], payload: &[u8]) -> Vec<u8> {
    caf_file(&[
        caf_chunk(b"desc", desc),
        caf_chunk(b"kuki", &alac().cookie()),
        caf_chunk(b"pakt", pakt),
        caf_data(payload),
    ])
}

fn listed(sizes: &[u8], payload: &[u8]) -> Vec<u8> {
    file(
        &desc(FRAME_LENGTH, 0),
        &table(3, FRAMES as i64, 0, 0, sizes),
        payload,
    )
}

fn honest() -> Vec<u8> {
    with_table(3, FRAMES as i64, 0, 0)
}

fn with_table(count: i64, valid: i64, priming: i32, remainder: i32) -> Vec<u8> {
    let packets = packets();
    file(
        &desc(FRAME_LENGTH, 0),
        &table(count, valid, priming, remainder, &sizes_of(&packets)),
        &packets.concat(),
    )
}

fn honest_output_bytes() -> u64 {
    convert_bytes(&honest(), "caf", OutputFormat::Wav)
        .result
        .unwrap()
        .output_bytes
}

fn refused(file: &[u8]) {
    assert_refused(&convert_bytes(file, "caf", OutputFormat::Wav), "caf");
}

#[test]
fn the_honest_file_converts_to_every_route() {
    for to in [
        OutputFormat::Wav,
        OutputFormat::Aiff,
        OutputFormat::Flac,
        OutputFormat::Au,
    ] {
        assert!(convert_bytes(&honest(), "caf", to).result.is_ok(), "{to:?}");
    }
}

#[test]
fn a_packet_count_beyond_the_table_or_the_data_is_refused() {
    for count in [
        0,
        4,
        5,
        1 << 20,
        1 << 40,
        i64::MAX,
        -1,
        i64::MIN,
        i64::from(i32::MAX),
    ] {
        refused(&with_table(count, FRAMES as i64, 0, 0));
    }
}

#[test]
fn a_packet_count_below_the_table_keeps_only_the_packets_it_counts() {
    for count in [1, 2] {
        let outcome = convert_bytes(
            &with_table(count, FRAMES as i64, 0, 0),
            "caf",
            OutputFormat::Wav,
        );
        let report = outcome.result.expect("the counted packets convert");
        assert!(report.output_bytes < honest_output_bytes(), "{count}");
        assert_eq!(
            report.output_bytes,
            honest_output_bytes() - (3 - count as u64) * u64::from(FRAME_LENGTH) * 4
        );
    }
}

#[test]
fn a_packet_table_that_counts_more_sizes_than_it_holds_is_refused() {
    let packets = packets();
    let sizes = sizes_of(&packets);
    for cut in 0..sizes.len() {
        refused(&listed(&sizes[..cut], &packets.concat()));
    }
}

#[test]
fn a_packet_table_shorter_than_its_fixed_fields_is_refused() {
    let packets = packets();
    let full = table(3, FRAMES as i64, 0, 0, &sizes_of(&packets));
    for cut in 0..24 {
        refused(&file(
            &desc(FRAME_LENGTH, 0),
            &full[..cut],
            &packets.concat(),
        ));
    }
}

#[test]
fn a_valid_frame_count_that_lies_is_clamped_or_refused() {
    for valid in [0, 1, 17, 47, 48, 49, 1 << 20, 1 << 40, i64::MAX] {
        let outcome = convert_bytes(&with_table(3, valid, 0, 0), "caf", OutputFormat::Wav);
        assert_converted_or_refused(&outcome, "caf", OutputFormat::Wav);
        if let Ok(report) = &outcome.result {
            assert!(report.output_bytes <= honest_output_bytes(), "{valid}");
        }
    }
    for valid in [-1, i64::MIN] {
        refused(&with_table(3, valid, 0, 0));
    }
}

#[test]
fn priming_and_remainder_that_lie_never_produce_more_than_the_packets_hold() {
    for (priming, remainder) in [
        (0, 0),
        (47, 0),
        (48, 0),
        (49, 0),
        (i32::MAX, 0),
        (0, 47),
        (0, 48),
        (0, i32::MAX),
        (24, 24),
        (30, 30),
        (-1, 0),
        (0, -1),
        (i32::MIN, 0),
        (0, i32::MIN),
    ] {
        let outcome = convert_bytes(
            &with_table(3, 0, priming, remainder),
            "caf",
            OutputFormat::Wav,
        );
        assert_converted_or_refused(&outcome, "caf", OutputFormat::Wav);
        if let Ok(report) = &outcome.result {
            assert!(report.output_bytes <= honest_output_bytes());
        }
    }
}

#[test]
fn priming_that_leaves_exactly_one_frame_converts_to_one_frame() {
    let wav = to_wav(&with_table(3, 0, 47, 0), "caf").unwrap();
    assert_eq!(wav.data.len(), 4);
}

#[test]
fn priming_or_remainder_that_leave_nothing_are_refused() {
    refused(&with_table(3, 0, 48, 0));
    refused(&with_table(3, 0, 0, 48));
    refused(&with_table(3, 0, 25, 24));
}

#[test]
fn a_packet_size_that_lies_is_refused() {
    let packets = packets();
    let real = packets[0].len() as u32;
    for size in [0, 1, real - 1, real + 1, 1 << 16, 1 << 20, (1 << 28) - 1] {
        let mut lied = packets.clone();
        let sizes: Vec<u8> = std::iter::once(size)
            .chain(packets[1..].iter().map(|packet| packet.len() as u32))
            .flat_map(vlq)
            .collect();
        lied[0].truncate(real as usize);
        refused(&listed(&sizes, &lied.concat()));
    }
}

#[test]
fn a_packet_size_in_more_than_five_bytes_is_refused() {
    let packets = packets();
    let mut sizes = vec![0x80, 0x80, 0x80, 0x80, 0x80, 0x00];
    sizes.extend(sizes_of(&packets[1..]));
    refused(&listed(&sizes, &packets.concat()));
}

#[test]
fn a_packet_size_in_five_bytes_that_overflows_32_bits_never_panics() {
    let packets = packets();
    for first in [0xFF_u8, 0x90, 0x88, 0x81] {
        let mut sizes = vec![first, 0xFF, 0xFF, 0xFF, 0x7F];
        sizes.extend(sizes_of(&packets[1..]));
        let outcome = convert_bytes(&listed(&sizes, &packets.concat()), "caf", OutputFormat::Wav);
        assert_converted_or_refused(&outcome, "caf", OutputFormat::Wav);
    }
}

#[test]
fn packets_that_run_past_the_data_chunk_are_refused() {
    let packets = packets();
    let all = packets.concat();
    for cut in [1, 2, 7, packets[2].len(), packets[2].len() + 1] {
        refused(&listed(&sizes_of(&packets), &all[..all.len() - cut]));
    }
}

#[test]
fn data_beyond_the_listed_packets_is_ignored() {
    let packets = packets();
    let mut all = packets.concat();
    all.extend([0xAB; 300]);
    let wav = to_wav(&listed(&sizes_of(&packets), &all), "caf").unwrap();
    assert_eq!(wav.data.len(), FRAMES * 4);
}

#[test]
fn frames_per_packet_that_lies_never_changes_how_much_audio_the_packets_hold() {
    for frames_per_packet in [0, 1, 15, 17, 1 << 16, u32::MAX] {
        let packets = packets();
        let outcome = convert_bytes(
            &file(
                &desc(frames_per_packet, 0),
                &table(3, 0, 0, 0, &sizes_of(&packets)),
                &packets.concat(),
            ),
            "caf",
            OutputFormat::Wav,
        );
        assert_converted_or_refused(&outcome, "caf", OutputFormat::Wav);
    }
}

#[test]
fn a_frame_count_beyond_the_sample_limit_is_refused_before_any_packet_is_read() {
    let packets = packets();
    let outcome = convert_bytes(
        &file(
            &desc(u32::MAX, 0),
            &table(3, 0, 0, 0, &sizes_of(&packets)),
            &packets.concat(),
        ),
        "caf",
        OutputFormat::Wav,
    );
    let error = outcome.result.expect_err("converted");
    assert_eq!(refusal(&error), "audio-duration-limit", "{error}");
}

#[test]
fn a_constant_packet_size_with_a_packet_list_is_refused() {
    let packets = packets();
    for bytes_per_packet in [1, 2, 64, u32::MAX] {
        refused(&file(
            &desc(FRAME_LENGTH, bytes_per_packet),
            &table(3, FRAMES as i64, 0, 0, &sizes_of(&packets)),
            &packets.concat(),
        ));
    }
}

#[test]
fn a_packet_table_at_the_size_cap_is_refused_or_converted_without_trouble() {
    let body = table(8_000_000, 0, 0, 0, &vec![1; 8_000_000]);
    let outcome = convert_bytes(
        &file(&desc(FRAME_LENGTH, 0), &body, &packets().concat()),
        "caf",
        OutputFormat::Wav,
    );
    assert_converted_or_refused(&outcome, "caf", OutputFormat::Wav);
}

#[test]
fn a_packet_table_one_byte_over_the_chunk_cap_is_refused_by_size() {
    let body = table(1, 0, 0, 0, &vec![1; (8 << 20) - 24 + 1]);
    let error = convert_bytes(
        &file(&desc(FRAME_LENGTH, 0), &body, &packets().concat()),
        "caf",
        OutputFormat::Wav,
    )
    .result
    .expect_err("converted");
    assert!(error.to_string().contains("pakt chunk"), "{error}");
}

#[test]
fn a_packet_table_in_a_pcm_file_is_ignored() {
    let pcm = signal(Depth::S16, 2, 40);
    let file = caf_pcm(
        44_100,
        2,
        16,
        CAF_LITTLE,
        &pcm,
        &[caf_chunk(b"pakt", &table(1 << 40, -5, -1, -1, &[0xFF; 9]))],
    );
    assert_eq!(to_wav(&file, "caf").unwrap().data, pcm);
}

const MP3_PACKETS: usize = 6;
const MP3_FRAMES: usize = MP3_PACKETS * mp3::FRAME_SAMPLES;
const F32_STEREO_FRAME: usize = 8;

fn mp3_frames_of(file: &[u8]) -> usize {
    to_wav(file, "caf").unwrap().data.len() / F32_STEREO_FRAME
}

fn mp3_honest() -> Vec<u8> {
    mp3::with_table(MP3_PACKETS, 0, 0, 0)
}

fn mp3_with_sizes(sizes: &[u8]) -> Vec<u8> {
    let packets = mp3::packets(MP3_PACKETS);
    mp3::file(
        &mp3::stereo_desc(),
        &mp3::table(MP3_PACKETS as i64, 0, 0, 0, sizes),
        &packets.concat(),
    )
}

#[test]
fn the_honest_mp3_file_converts_to_every_route_with_every_frame() {
    for to in [
        OutputFormat::Wav,
        OutputFormat::Aiff,
        OutputFormat::Flac,
        OutputFormat::Au,
    ] {
        assert!(
            convert_bytes(&mp3_honest(), "caf", to).result.is_ok(),
            "{to:?}"
        );
    }
    assert_eq!(mp3_frames_of(&mp3_honest()), MP3_FRAMES);
}

#[test]
fn an_mp3_packet_count_beyond_the_table_or_the_data_is_refused() {
    for count in [
        0,
        7,
        8,
        1 << 20,
        1 << 40,
        i64::MAX,
        -1,
        i64::MIN,
        i64::from(i32::MAX),
    ] {
        refused(&mp3::file(
            &mp3::stereo_desc(),
            &mp3::table(count, 0, 0, 0, &mp3::sizes_of(&mp3::packets(MP3_PACKETS))),
            &mp3::packets(MP3_PACKETS).concat(),
        ));
    }
}

#[test]
fn an_mp3_packet_count_below_the_table_keeps_only_the_packets_it_counts() {
    let packets = mp3::packets(MP3_PACKETS);
    for count in 1..MP3_PACKETS {
        let file = mp3::file(
            &mp3::stereo_desc(),
            &mp3::table(count as i64, 0, 0, 0, &mp3::sizes_of(&packets)),
            &packets.concat(),
        );
        assert_eq!(mp3_frames_of(&file), count * mp3::FRAME_SAMPLES, "{count}");
    }
}

#[test]
fn an_mp3_packet_table_that_counts_more_sizes_than_it_holds_is_refused() {
    let sizes = mp3::sizes_of(&mp3::packets(MP3_PACKETS));
    for cut in 0..sizes.len() {
        refused(&mp3_with_sizes(&sizes[..cut]));
    }
}

#[test]
fn an_mp3_packet_table_shorter_than_its_fixed_fields_is_refused() {
    let packets = mp3::packets(MP3_PACKETS);
    let full = mp3::table(MP3_PACKETS as i64, 0, 0, 0, &mp3::sizes_of(&packets));
    for cut in 0..24 {
        refused(&mp3::file(
            &mp3::stereo_desc(),
            &full[..cut],
            &packets.concat(),
        ));
    }
}

#[test]
fn an_mp3_packet_size_that_lies_is_refused_at_every_position() {
    let packets = mp3::packets(MP3_PACKETS);
    for at in 0..MP3_PACKETS {
        let real = packets[at].len() as u32;
        for size in [
            0,
            1,
            3,
            4,
            real - 1,
            real + 1,
            1_441,
            1_442,
            1 << 16,
            u32::MAX,
        ] {
            let sizes: Vec<u8> = packets
                .iter()
                .enumerate()
                .map(|(index, packet)| {
                    if index == at {
                        size
                    } else {
                        packet.len() as u32
                    }
                })
                .flat_map(vlq)
                .collect();
            refused(&mp3_with_sizes(&sizes));
        }
    }
}

#[test]
fn an_mp3_packet_size_in_more_than_five_bytes_is_refused() {
    let mut sizes = vec![0x80, 0x80, 0x80, 0x80, 0x80, 0x00];
    sizes.extend(mp3::sizes_of(&mp3::packets(MP3_PACKETS)[1..]));
    refused(&mp3_with_sizes(&sizes));
}

#[test]
fn an_mp3_packet_size_in_five_bytes_that_overflows_32_bits_never_panics() {
    for first in [0xFF_u8, 0x90, 0x88, 0x81] {
        let mut sizes = vec![first, 0xFF, 0xFF, 0xFF, 0x7F];
        sizes.extend(mp3::sizes_of(&mp3::packets(MP3_PACKETS)[1..]));
        refused(&mp3_with_sizes(&sizes));
    }
}

#[test]
fn an_mp3_valid_frame_count_is_honoured_below_the_packets_and_clamped_above_them() {
    for valid in [
        1,
        17,
        1_152,
        1_153,
        MP3_FRAMES as i64 - 1,
        MP3_FRAMES as i64,
    ] {
        assert_eq!(
            mp3_frames_of(&mp3::with_table(MP3_PACKETS, valid, 0, 0)),
            valid as usize
        );
    }
    for valid in [MP3_FRAMES as i64 + 1, 1 << 20, 1 << 40, i64::MAX] {
        assert_eq!(
            mp3_frames_of(&mp3::with_table(MP3_PACKETS, valid, 0, 0)),
            MP3_FRAMES
        );
    }
    for valid in [-1, i64::MIN] {
        refused(&mp3::with_table(MP3_PACKETS, valid, 0, 0));
    }
}

#[test]
fn mp3_priming_and_remainder_trim_exactly_and_never_produce_more_than_the_packets_hold() {
    for (priming, remainder) in [
        (1, 0),
        (1_105, 0),
        (1_152, 0),
        (0, 1),
        (0, 1_152),
        (1_105, 100),
    ] {
        assert_eq!(
            mp3_frames_of(&mp3::with_table(MP3_PACKETS, 0, priming, remainder)),
            MP3_FRAMES - priming as usize - remainder as usize
        );
    }
    for (priming, remainder) in [
        (i32::MAX, 0),
        (0, i32::MAX),
        (-1, 0),
        (0, -1),
        (i32::MIN, 0),
        (0, i32::MIN),
        (MP3_FRAMES as i32, 0),
        (0, MP3_FRAMES as i32),
        (3_456, 3_456),
    ] {
        refused(&mp3::with_table(MP3_PACKETS, 0, priming, remainder));
    }
}

#[test]
fn mp3_priming_that_leaves_exactly_one_frame_converts_to_one_frame() {
    assert_eq!(
        mp3_frames_of(&mp3::with_table(MP3_PACKETS, 0, MP3_FRAMES as i32 - 1, 0)),
        1
    );
}

#[test]
fn an_mp3_frame_length_in_the_desc_does_not_change_the_samples() {
    let packets = mp3::packets(MP3_PACKETS);
    for per_packet in [0, 1, 576, 1_152, 4_096, u32::MAX] {
        let file = mp3::file(
            &mp3::desc(per_packet, 0, 2, 44_100),
            &mp3::table(MP3_PACKETS as i64, 0, 0, 0, &mp3::sizes_of(&packets)),
            &packets.concat(),
        );
        assert_eq!(mp3_frames_of(&file), MP3_FRAMES, "{per_packet}");
    }
}

#[test]
fn an_mp3_payload_without_a_packet_table_or_with_fixed_size_packets_is_refused_by_name() {
    let packets = mp3::packets(MP3_PACKETS);
    let message = |file: &[u8]| {
        convert_bytes(file, "caf", OutputFormat::Wav)
            .result
            .unwrap_err()
            .to_string()
    };
    let bare = caf_file(&[
        caf_chunk(b"desc", &mp3::stereo_desc()),
        caf_data(&packets.concat()),
    ]);
    assert!(
        message(&bare).contains("the MP3 audio has no packet table"),
        "{}",
        message(&bare)
    );
    for bytes in [1, 417, 418, u32::MAX] {
        let fixed = mp3::file(
            &mp3::desc(1_152, bytes, 2, 44_100),
            &mp3::table(MP3_PACKETS as i64, 0, 0, 0, &mp3::sizes_of(&packets)),
            &packets.concat(),
        );
        assert!(message(&fixed).contains("fixed-size packets"), "{bytes}");
    }
}

#[test]
fn an_mp3_packet_that_is_not_a_frame_of_the_stream_is_refused_at_every_position() {
    let packets = mp3::packets(MP3_PACKETS);
    let sizes = mp3::sizes_of(&packets);
    for at in 0..MP3_PACKETS {
        for wipe in [
            [0, 0, 0, 0],
            [0xFF, 0xFB, 0x90, 0xFF],
            [0xFF, 0xFD, 0x90, 0x00],
        ] {
            let mut lied = packets.clone();
            lied[at][..4].copy_from_slice(&wipe);
            refused(&mp3::file(
                &mp3::stereo_desc(),
                &mp3::table(MP3_PACKETS as i64, 0, 0, 0, &sizes),
                &lied.concat(),
            ));
        }
    }
}

#[test]
fn an_mp3_packet_with_a_damaged_body_still_converts_with_every_frame() {
    let packets = mp3::packets(MP3_PACKETS);
    for at in 0..MP3_PACKETS {
        let mut damaged = packets.clone();
        damaged[at][4..].fill(0xA5);
        let file = mp3::file(
            &mp3::stereo_desc(),
            &mp3::table(MP3_PACKETS as i64, 0, 0, 0, &mp3::sizes_of(&packets)),
            &damaged.concat(),
        );
        assert_eq!(mp3_frames_of(&file), MP3_FRAMES, "{at}");
    }
}

#[test]
fn an_mp3_payload_of_another_layer_or_free_format_is_refused_by_name() {
    for (word, wanted) in [
        ([0xFF, 0xFD, 0x90, 0x00], "Layer 2"),
        ([0xFF, 0xFF, 0x90, 0x00], "Layer 1"),
        ([0xFF, 0xFB, 0x00, 0x00], "free-format"),
    ] {
        let mut frame = vec![0; 417];
        frame[..4].copy_from_slice(&word);
        let file = mp3::file(
            &mp3::stereo_desc(),
            &mp3::table(1, 0, 0, 0, &mp3::sizes_of(&[frame.clone()])),
            &frame,
        );
        let error = convert_bytes(&file, "caf", OutputFormat::Wav)
            .result
            .unwrap_err()
            .to_string();
        assert!(error.contains(wanted), "{wanted}: {error}");
    }
}

#[test]
fn mp3_priming_or_remainder_past_the_packets_leave_nothing_even_with_a_valid_frame_count() {
    for valid in [1, 100, MP3_FRAMES as i64] {
        refused(&mp3::with_table(MP3_PACKETS, valid, i32::MAX, 0));
        refused(&mp3::with_table(MP3_PACKETS, valid, 0, i32::MAX));
        refused(&mp3::with_table(
            MP3_PACKETS,
            valid,
            MP3_FRAMES as i32 + 1,
            0,
        ));
        refused(&mp3::with_table(
            MP3_PACKETS,
            valid,
            0,
            MP3_FRAMES as i32 + 1,
        ));
    }
}
