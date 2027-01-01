use std::path::Path;

use iqleb_core::audio::{
    open_flac, open_wav, AlacStreamConfig, PcmDecoder, SampleFormat, CHUNK_SAMPLES,
};
use iqleb_core::OutputFormat;

use super::support::{decode_packets, encode_all};
use crate::audio_formats::support::{run, signal, wav, Depth};

fn pcm_samples(decoder: &mut dyn PcmDecoder) -> (u32, u16, u8, Vec<i32>) {
    let info = decoder.info().clone();
    let depth = match info.spec.format {
        SampleFormat::S16 => 16,
        SampleFormat::S24 => 24,
        SampleFormat::S32 => 32,
        other => panic!("unexpected {other}"),
    };
    let mut samples = Vec::new();
    while let Some(chunk) = decoder.next_chunk(CHUNK_SAMPLES).unwrap() {
        let width = depth / 8;
        for bytes in chunk.bytes().chunks_exact(width) {
            samples.push(match depth {
                16 => i32::from(i16::from_le_bytes([bytes[0], bytes[1]])),
                24 => i32::from_le_bytes([0, bytes[0], bytes[1], bytes[2]]) >> 8,
                _ => i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            });
        }
    }
    (
        info.spec.sample_rate,
        info.spec.layout.channels(),
        depth as u8,
        samples,
    )
}

fn assert_round_trip(path: &Path, opener: fn(&Path) -> Box<dyn PcmDecoder>, label: &str) {
    let (rate, channels, depth, samples) = pcm_samples(opener(path).as_mut());
    let config = AlacStreamConfig {
        sample_rate: rate,
        channels,
        bit_depth: depth,
    };
    let (cookie, packets) = encode_all(config, &samples);
    assert_eq!(decode_packets(&cookie, &packets), samples, "{label}");
}

#[test]
fn wav_sources_round_trip_through_alac_bit_exact() {
    let dir = tempfile::tempdir().unwrap();
    for depth in [Depth::S16, Depth::S24, Depth::S32] {
        for channels in [1_u16, 2, 6] {
            let data = signal(depth, usize::from(channels), 10_000);
            let path = dir.path().join("source.wav");
            std::fs::write(&path, wav(44_100, channels, depth, &data)).unwrap();
            assert_round_trip(
                &path,
                |path| Box::new(open_wav(path).unwrap()),
                &format!("wav {depth:?} {channels}"),
            );
        }
    }
}

#[test]
fn flac_sources_round_trip_through_alac_bit_exact() {
    let dir = tempfile::tempdir().unwrap();
    for depth in [Depth::S16, Depth::S24] {
        for channels in [1_u16, 2, 6] {
            let data = signal(depth, usize::from(channels), 10_000);
            let source = dir.path().join("source.wav");
            let flac = dir.path().join("source.flac");
            std::fs::write(&source, wav(48_000, channels, depth, &data)).unwrap();
            run(&source, &flac, OutputFormat::Flac).unwrap();
            assert_round_trip(
                &flac,
                |path| Box::new(open_flac(path).unwrap()),
                &format!("flac {depth:?} {channels}"),
            );
        }
    }
}
