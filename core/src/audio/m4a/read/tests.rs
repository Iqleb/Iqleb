use std::io::Write;

use super::super::super::alac::AlacConfig;
use super::super::super::formats::AnyDecoder;
use super::*;

const PACKET: [u8; 9] = [0, 0, 0x12, 0, 0, 0, 0x02, 0, 0];
const SIZE: u32 = PACKET.len() as u32;

fn decoder(packets: usize, offsets: Vec<u64>, per_chunk: u32, skip: u64) -> M4aDecoder {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(&PACKET.repeat(packets)).unwrap();
    let config = AlacConfig {
        frame_length: 16,
        bit_depth: 16,
        pb: 40,
        mb: 10,
        kb: 14,
        channels: 1,
        avg_bit_rate: 0,
        sample_rate: 44_100,
    };
    let len = file.metadata().unwrap().len();
    let count = offsets.len() as u64 * u64::from(per_chunk);
    M4aDecoder {
        info: StreamInfo {
            container: "M4A",
            codec: CodecInfo {
                name: "ALAC",
                lossy: false,
            },
            spec: PcmSpec {
                sample_rate: 44_100,
                layout: alac_layout(1),
                format: format_of(16),
            },
            total_frames: Some(count - skip),
            bit_depth: Some(16),
            bitrate_bps: None,
        },
        tags: AudioTags::default(),
        file: BufReader::new(file),
        len,
        table: Table {
            offsets,
            runs: vec![(1, per_chunk)],
            sizes: Vec::new(),
            fixed: Some(SIZE),
            count,
            next: 0,
            chunk: 0,
            run: 0,
            in_chunk: 0,
            cursor: 0,
        },
        frames: AlacFrames::new(config),
        max_packet: 1024,
        depth: 16,
        taken: 0,
        available: 0,
        skip,
        remaining: count - skip,
        unread: len,
    }
}

fn drain(decoder: &mut M4aDecoder) -> (u64, Result<u64, CodecError>) {
    STEPS.with(|steps| steps.set(0));
    let mut frames = 0;
    let result = loop {
        match decoder.next_chunk(1024) {
            Ok(Some(chunk)) => frames += chunk.frames() as u64,
            Ok(None) => break Ok(frames),
            Err(error) => break Err(error),
        }
    };
    (STEPS.with(|steps| steps.get()), result)
}

#[test]
fn packet_steps_are_linear_in_the_count() {
    for seed in 0..3 {
        let family = |n: usize| {
            let count = (n * n) as u64;
            decoder(n, vec![0; n], n as u32, [0, count / 2, count - 1][seed])
        };
        let (small, _) = drain(&mut family(100));
        let (large, result) = drain(&mut family(800));
        assert!(small > 0);
        assert!(large <= 8 * small + 64, "seed {seed}: {small} -> {large}");
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("does not match the file"),
            "seed {seed}"
        );
    }
}

#[test]
fn the_reader_family_reads_at_the_limit_and_not_past_it() {
    let offsets = |count: u64| (0..count).map(|at| at % 5 * u64::from(SIZE)).collect();
    let (steps, frames) = drain(&mut decoder(5, offsets(5), 1, 0));
    assert_eq!(steps, 5 * u64::from(SIZE));
    assert_eq!(frames.unwrap(), 5);
    assert!(drain(&mut decoder(5, offsets(6), 1, 0)).1.is_err());
}

#[test]
fn advance_reads_one_packet_at_a_time_until_audio_is_ready() {
    let offsets = (0..5).map(|at| at * u64::from(SIZE)).collect();
    let mut decoder = decoder(5, offsets, 1, 3);
    STEPS.with(|steps| steps.set(0));
    let read = || STEPS.with(|steps| steps.get()) / u64::from(SIZE);
    for packet in 1..=3 {
        assert!(decoder.advance().unwrap());
        assert_eq!(read(), packet);
    }
    for _ in 0..2 {
        assert!(!decoder.advance().unwrap());
        assert_eq!(read(), 4);
    }
    assert_eq!(drain(&mut decoder).1.unwrap(), 2);
    assert!(!decoder.advance().unwrap());
}

#[test]
fn the_dispatching_decoder_advances_the_reader() {
    let offsets = (0..2).map(|at| at * u64::from(SIZE)).collect();
    let mut decoder = AnyDecoder::M4a(Box::new(decoder(2, offsets, 1, 1)));
    assert!(decoder.advance().unwrap());
    assert!(!decoder.advance().unwrap());
}
