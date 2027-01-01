use std::path::PathBuf;

use iqleb_core::{InputFormat, OutputFormat};

use super::super::audio_caf_au::bounded_work::{
    assert_progress_is_linear, measure_bytes, Measured,
};

const FRAMES_AT_N: u64 = 16_000;

const WRITERS: [OutputFormat; 5] = [
    OutputFormat::Wav,
    OutputFormat::Aiff,
    OutputFormat::Flac,
    OutputFormat::Caf,
    OutputFormat::Au,
];

fn bounds_fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/ogg-vorbis/bounds")
            .join(name),
    )
    .unwrap()
}

fn at_n_and_8n(to: OutputFormat) -> [Measured; 2] {
    ["mono-8k-n.ogg", "mono-8k-8n.ogg"]
        .map(|name| measure_bytes(&bounds_fixture(name), "ogg", InputFormat::OggVorbis, to))
}

#[test]
fn the_memory_charge_is_the_same_at_n_and_at_8n_frames() {
    for to in WRITERS {
        let [(small, _), (large, _)] = at_n_and_8n(to);
        assert_eq!(small.peak_memory_bytes, large.peak_memory_bytes, "{to:?}");
        assert!(large.peak_memory_bytes > 0, "{to:?}");
    }
}

#[test]
fn frames_and_output_grow_linearly_from_n_to_8n() {
    for to in WRITERS {
        let [(small, _), (large, _)] = at_n_and_8n(to);
        assert_eq!(small.frames_in, FRAMES_AT_N, "{to:?}");
        assert_eq!(large.frames_in, 8 * FRAMES_AT_N, "{to:?}");
        assert_eq!(large.frames_out, 8 * small.frames_out, "{to:?}");
        assert!(
            large.output_bytes <= 8 * small.output_bytes + small.output_bytes / 50 + 1_024,
            "{to:?}: {} against {}",
            large.output_bytes,
            small.output_bytes
        );
    }
}

#[test]
fn progress_calls_grow_no_faster_than_the_input_and_never_go_backwards() {
    for to in WRITERS {
        let [(_, small), (_, large)] = at_n_and_8n(to);
        assert_progress_is_linear(&format!("{to:?}"), &small, &large);
    }
}
