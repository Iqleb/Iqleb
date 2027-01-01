use std::sync::{LazyLock, Mutex};

use iqleb_core::audio::CHUNK_SAMPLES;
use iqleb_core::{InputFormat, OutputFormat};

use super::super::audio_caf_au::bounded_work::{
    assert_progress_is_linear, measure_bytes, Measured,
};
use super::support::*;
use crate::common::parallel;

const N: usize = 2 * CHUNK_SAMPLES + 123;

type Reader = (&'static str, InputFormat, fn(u16, usize) -> Vec<u8>);

const READERS: [Reader; 3] = [
    ("wav", InputFormat::Wav, wav_file),
    ("aiff", InputFormat::Aiff, aiff_file),
    ("flac", InputFormat::Flac, flac_file),
];
const WRITERS: [OutputFormat; 3] = [OutputFormat::Wav, OutputFormat::Aiff, OutputFormat::Flac];

static AT_N_AND_8N: LazyLock<Vec<(&str, OutputFormat, Measured, Measured)>> = LazyLock::new(|| {
    let measured = Mutex::new(Vec::new());
    parallel::for_each(&READERS, |&(reader, format, file)| {
        let inputs = [N, 8 * N].map(|frames| file(1, frames));
        for writer in WRITERS {
            let [small, large] = inputs
                .each_ref()
                .map(|input| measure_bytes(input, reader, format, writer));
            measured
                .lock()
                .unwrap()
                .push((reader, writer, small, large));
        }
    });
    measured.into_inner().unwrap()
});

#[test]
fn the_memory_charge_is_the_same_at_n_and_at_8n_frames() {
    for (reader, writer, (small, _), (large, _)) in AT_N_AND_8N.iter() {
        assert_eq!(
            small.peak_memory_bytes, large.peak_memory_bytes,
            "{reader} to {writer:?}"
        );
        assert!(large.peak_memory_bytes > 0);
    }
}

#[test]
fn frames_and_output_grow_linearly_from_n_to_8n() {
    for (reader, writer, (small, _), (large, _)) in AT_N_AND_8N.iter() {
        assert_eq!(small.frames_in, N as u64);
        assert_eq!(large.frames_in, 8 * N as u64);
        assert_eq!(large.frames_out, 8 * small.frames_out);
        assert!(
            large.output_bytes <= 8 * small.output_bytes + 1_024,
            "{reader} to {writer:?}: {} against {}",
            large.output_bytes,
            small.output_bytes
        );
    }
}

#[test]
fn progress_calls_grow_no_faster_than_the_input_and_never_go_backwards() {
    for (reader, writer, (_, small), (_, large)) in AT_N_AND_8N.iter() {
        assert_progress_is_linear(&format!("{reader} to {writer:?}"), small, large);
    }
}
