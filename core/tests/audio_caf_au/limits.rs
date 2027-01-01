use iqleb_core::audio::{MAX_CHANNELS, MAX_SAMPLE_RATE, MIN_SAMPLE_RATE};
use iqleb_core::OutputFormat;

use super::mp3_payload as mp3;
use super::support::*;

fn caf_at(rate: f64, channels: u32) -> Vec<u8> {
    let desc = caf_desc(
        rate,
        b"lpcm",
        CAF_LITTLE,
        channels.wrapping_mul(2),
        1,
        channels,
        16,
    );
    caf_file(&[
        caf_chunk(b"desc", &desc),
        caf_data(&signal(Depth::S16, channels.min(64) as usize, 8)),
    ])
}

fn au_at(rate: u32, channels: u32) -> Vec<u8> {
    au_file(
        AU_S16,
        rate,
        channels,
        &be(&signal(Depth::S16, channels.min(64) as usize, 8), 2),
        &[],
    )
}

fn kind_of(file: &[u8], extension_in: &str) -> String {
    let error = convert_bytes(file, extension_in, OutputFormat::Wav)
        .result
        .expect_err("converted");
    refusal(&error).to_string()
}

#[test]
fn sample_rates_at_the_limits_convert_and_one_step_beyond_is_refused_by_name() {
    for rate in [MIN_SAMPLE_RATE, 8_000, 44_100, 192_000, MAX_SAMPLE_RATE] {
        assert!(
            convert_bytes(&caf_at(f64::from(rate), 2), "caf", OutputFormat::Wav)
                .result
                .is_ok()
        );
        assert!(convert_bytes(&au_at(rate, 2), "au", OutputFormat::Wav)
            .result
            .is_ok());
    }
    for rate in [
        0,
        1,
        MIN_SAMPLE_RATE - 1,
        MAX_SAMPLE_RATE + 1,
        1 << 24,
        u32::MAX,
    ] {
        assert_eq!(
            kind_of(&caf_at(f64::from(rate), 2), "caf"),
            "audio-sample-rate",
            "{rate}"
        );
        assert_eq!(
            kind_of(&au_at(rate, 2), "au"),
            "audio-sample-rate",
            "{rate}"
        );
    }
}

#[test]
fn caf_rates_that_are_not_whole_numbers_of_hertz_are_refused() {
    for rate in [
        44_100.5,
        0.5,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -0.0,
        -44_100.0,
        1e300,
        f64::from(u32::MAX) + 1.0,
        f64::MIN_POSITIVE,
    ] {
        assert_refused(
            &convert_bytes(&caf_at(rate, 2), "caf", OutputFormat::Wav),
            "caf",
        );
    }
}

#[test]
fn channel_counts_up_to_the_limit_convert_and_beyond_it_are_refused_by_name() {
    for channels in [1, 2, 6, 8, u32::from(MAX_CHANNELS)] {
        assert!(
            convert_bytes(&caf_at(48_000.0, channels), "caf", OutputFormat::Wav)
                .result
                .is_ok(),
            "caf {channels}"
        );
        assert!(
            convert_bytes(&au_at(48_000, channels), "au", OutputFormat::Wav)
                .result
                .is_ok(),
            "au {channels}"
        );
    }
    for channels in [u32::from(MAX_CHANNELS) + 1, 64, 255, 256, 65_535] {
        assert_eq!(
            kind_of(&caf_at(48_000.0, channels), "caf"),
            "audio-channel-limit",
            "{channels}"
        );
        assert_eq!(
            kind_of(&au_at(48_000, channels), "au"),
            "audio-channel-limit",
            "{channels}"
        );
    }
    for channels in [0, 65_536, 1 << 24, u32::MAX] {
        assert_refused(
            &convert_bytes(&caf_at(48_000.0, channels), "caf", OutputFormat::Wav),
            "caf",
        );
        assert_refused(
            &convert_bytes(&au_at(48_000, channels), "au", OutputFormat::Wav),
            "au",
        );
    }
}

#[test]
fn a_wide_file_converts_to_every_writer_that_can_hold_it_or_is_refused_by_name() {
    let file = au_at(48_000, 12);
    for to in [
        OutputFormat::Wav,
        OutputFormat::Aiff,
        OutputFormat::Flac,
        OutputFormat::Caf,
    ] {
        let outcome = convert_bytes(&file, "au", to);
        assert_converted_or_refused(&outcome, "au", to);
    }
}

#[test]
fn a_frame_size_that_does_not_fit_the_channel_count_is_refused() {
    for (bytes_per_packet, channels) in [(3, 2), (5, 2), (0, 2), (u32::MAX, 2), (2, 2), (1, 1)] {
        let desc = caf_desc(
            44_100.0,
            b"lpcm",
            CAF_LITTLE,
            bytes_per_packet,
            1,
            channels,
            16,
        );
        let file = caf_file(&[caf_chunk(b"desc", &desc), caf_data(&[0; 64])]);
        assert_refused(&convert_bytes(&file, "caf", OutputFormat::Wav), "caf");
    }
}

#[test]
fn a_frames_per_packet_other_than_one_is_refused_for_linear_pcm() {
    for frames in [0, 2, 1024, u32::MAX] {
        let desc = caf_desc(44_100.0, b"lpcm", CAF_LITTLE, 4, frames, 2, 16);
        let file = caf_file(&[caf_chunk(b"desc", &desc), caf_data(&[0; 64])]);
        assert_refused(&convert_bytes(&file, "caf", OutputFormat::Wav), "caf");
    }
}

#[test]
fn an_mp3_payload_whose_frames_disagree_with_the_desc_is_refused_by_name() {
    let packets = mp3::packets(3);
    let sizes = mp3::sizes_of(&packets);
    for (rate, channels) in [
        (MIN_SAMPLE_RATE, 2),
        (22_050, 2),
        (48_000, 2),
        (MAX_SAMPLE_RATE, 2),
        (44_100, 1),
        (44_100, 3),
        (44_100, 8),
        (44_100, 64),
    ] {
        let file = mp3::file(
            &mp3::desc(1_152, 0, channels, rate),
            &mp3::table(3, 0, 0, 0, &sizes),
            &packets.concat(),
        );
        let error = convert_bytes(&file, "caf", OutputFormat::Wav)
            .result
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("disagree on rate or channels"),
            "{rate} {channels}: {error}"
        );
    }
}

#[test]
fn an_mp3_payload_at_its_own_rate_and_channels_converts() {
    let packets = mp3::packets(3);
    let file = mp3::file(
        &mp3::stereo_desc(),
        &mp3::table(3, 0, 0, 0, &mp3::sizes_of(&packets)),
        &packets.concat(),
    );
    assert!(convert_bytes(&file, "caf", OutputFormat::Wav)
        .result
        .is_ok());
}
