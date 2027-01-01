use std::cell::RefCell;
use std::sync::{LazyLock, Mutex};

use iqleb_core::audio::{
    convert_audio, encoder, open_decoder, AudioLimits, AudioOptions, AudioProgress, AudioReport,
    AudioRequest, CHUNK_SAMPLES,
};
use iqleb_core::{ConversionCancellation, InputFormat, OnExisting, OutputFormat};

use super::inputs::*;
use super::mp3_payload::FRAME_SAMPLES;
use super::support::*;
use crate::common::parallel;

const N: usize = 2 * CHUNK_SAMPLES + 123;
const PACKET_FRAMES: usize = 1024;
const TABLE_BYTES_PER_PACKET: usize = 8;
const MP3_TABLE_BYTES_PER_PACKET: usize = 4;

pub type Measured = (AudioReport, Vec<AudioProgress>);

pub fn measure_bytes(
    bytes: &[u8],
    extension_in: &str,
    format: InputFormat,
    to: OutputFormat,
) -> Measured {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), &format!("in.{extension_in}"), bytes);
    let output = dir.path().join("out.bin");
    let cancellation = ConversionCancellation::new();
    let request = AudioRequest {
        input: &path,
        output: &output,
        options: &AudioOptions::default(),
        limits: &AudioLimits::default(),
        on_existing: OnExisting::Replace,
        cancellation: &cancellation,
    };
    let seen = RefCell::new(Vec::new());
    let report = convert_audio(
        &request,
        &mut open_decoder(format, &path).unwrap(),
        &mut encoder(to, &AudioOptions::default()).unwrap(),
        |progress| seen.borrow_mut().push(progress),
    )
    .unwrap();
    (report, seen.into_inner())
}

pub fn assert_progress_is_linear(route: &str, small: &[AudioProgress], large: &[AudioProgress]) {
    assert!(large.len() <= 8 * small.len(), "{route}");
    for calls in [small, large] {
        assert_eq!(calls.first().unwrap().decoded_frames, 0, "{route}");
        assert!(
            calls
                .windows(2)
                .all(|pair| pair[0].decoded_frames <= pair[1].decoded_frames),
            "{route}"
        );
        let last = calls.last().unwrap();
        assert_eq!(last.decoded_frames, last.total_frames.unwrap(), "{route}");
    }
}

static AT_N_AND_8N: LazyLock<Vec<(Reader, OutputFormat, Measured, Measured)>> =
    LazyLock::new(|| {
        let measured = Mutex::new(Vec::new());
        parallel::for_each(&READERS, |&reader| {
            let [small, large] = [N, 8 * N].map(|frames| input(reader, frames));
            for to in reader.targets() {
                let [small, large] = [&small, &large]
                    .map(|bytes| measure_bytes(bytes, reader.extension(), reader.format(), to));
                measured.lock().unwrap().push((reader, to, small, large));
            }
        });
        measured.into_inner().unwrap()
    });

#[test]
fn the_memory_charge_is_the_same_at_n_and_at_8n_frames() {
    for (reader, to, (small, _), (large, _)) in AT_N_AND_8N.iter() {
        let packets = |frames: usize| frames.div_ceil(PACKET_FRAMES);
        let table = match reader {
            Reader::CafAlac | Reader::M4aAlac => {
                TABLE_BYTES_PER_PACKET * (packets(8 * N) - packets(N))
            }
            Reader::CafMp3 => {
                MP3_TABLE_BYTES_PER_PACKET
                    * (8 * N)
                        .div_ceil(FRAME_SAMPLES)
                        .saturating_sub(N.div_ceil(FRAME_SAMPLES))
            }
            _ => 0,
        };
        assert!(
            small.peak_memory_bytes <= large.peak_memory_bytes
                && large.peak_memory_bytes <= small.peak_memory_bytes + table,
            "{reader:?} to {to:?}: {} then {}",
            small.peak_memory_bytes,
            large.peak_memory_bytes
        );
        assert!(large.peak_memory_bytes > 0);
    }
}

#[test]
fn frames_and_output_grow_linearly_from_n_to_8n() {
    for (reader, to, (small, _), (large, _)) in AT_N_AND_8N.iter() {
        assert_eq!(small.frames_in, N as u64, "{reader:?}");
        assert_eq!(large.frames_in, 8 * N as u64, "{reader:?}");
        assert_eq!(large.frames_out, 8 * small.frames_out, "{reader:?}");
        assert!(
            large.output_bytes <= 8 * small.output_bytes + small.output_bytes / 50 + 1_024,
            "{reader:?} to {to:?}: {} against {}",
            large.output_bytes,
            small.output_bytes
        );
    }
}

#[test]
fn progress_calls_grow_no_faster_than_the_input_and_never_go_backwards() {
    for (reader, to, (_, small), (_, large)) in AT_N_AND_8N.iter() {
        assert_progress_is_linear(&format!("{reader:?} to {to:?}"), small, large);
    }
}

#[test]
fn the_mp3_packet_table_is_charged_four_bytes_per_packet() {
    let packets = |frames: usize| frames.div_ceil(FRAME_SAMPLES);
    let mp3 = AT_N_AND_8N
        .iter()
        .filter(|(reader, ..)| matches!(reader, Reader::CafMp3));
    for (_, to, (small, _), (large, _)) in mp3 {
        assert_eq!(
            large.peak_memory_bytes - small.peak_memory_bytes,
            MP3_TABLE_BYTES_PER_PACKET * (packets(8 * N) - packets(N)),
            "{to:?}"
        );
    }
}
