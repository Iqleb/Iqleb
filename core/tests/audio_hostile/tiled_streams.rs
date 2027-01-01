use std::path::PathBuf;

use iqleb_core::{InputFormat, OutputFormat};

use super::super::audio_caf_au::bounded_work::measure_bytes;
use super::support::*;

const WRITERS: [OutputFormat; 4] = [
    OutputFormat::Wav,
    OutputFormat::Flac,
    OutputFormat::Caf,
    OutputFormat::Au,
];

fn fixture_bytes(folder: &str, name: &str) -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(folder)
            .join(name),
    )
    .unwrap()
}

fn tiled_mp3(name: &str, copies: usize) -> Vec<u8> {
    fixture_bytes("mp3", name).repeat(copies)
}

#[test]
fn mp3_work_grows_linearly_with_the_number_of_frames() {
    for to in WRITERS {
        let at = |copies: usize| {
            measure_bytes(
                &tiled_mp3("no_xing.mp3", copies),
                "mp3",
                InputFormat::Mp3,
                to,
            )
        };
        let (one, _) = at(1);
        let (two, _) = at(2);
        let (small, small_calls) = at(8);
        let (large, large_calls) = at(64);
        let tile = two.frames_in - one.frames_in;
        assert!(tile > 0);
        assert_eq!(large.frames_in - small.frames_in, 56 * tile, "{to:?}");
        assert_eq!(small.peak_memory_bytes, large.peak_memory_bytes, "{to:?}");
        assert!(
            large.output_bytes <= 8 * small.output_bytes + small.output_bytes / 50 + 1_024,
            "{to:?}: {} against {}",
            large.output_bytes,
            small.output_bytes
        );
        assert!(large_calls.len() <= 8 * small_calls.len(), "{to:?}");
        assert!(large_calls
            .windows(2)
            .all(|pair| pair[0].decoded_frames <= pair[1].decoded_frames));
    }
}

fn every_step_cancels_cleanly(label: &str, bytes: &[u8], extension_in: &str, minimum: usize) {
    for to in WRITERS {
        let (finished, _, total) = cancelled_at(bytes, extension_in, to, usize::MAX);
        assert!(finished.is_ok(), "{label} to {to:?}");
        assert!(total >= minimum, "{label}: {total} progress calls");
        for step in 1..total {
            let (result, left, _) = cancelled_at(bytes, extension_in, to, step);
            let error = result.expect_err(&format!("{label} to {to:?} step {step}"));
            assert_eq!(error.kind(), "cancelled", "{label} step {step}");
            assert_eq!(left, [format!("in.{extension_in}")], "{label} step {step}");
        }
        let (result, left, _) = cancelled_at(bytes, extension_in, to, total);
        assert!(result.is_ok(), "{label} to {to:?} at the last step");
        assert_eq!(left.len(), 2);
    }
}

#[test]
fn an_mp3_cancels_at_every_progress_step_and_leaves_only_the_input() {
    every_step_cancels_cleanly("no_xing.mp3", &tiled_mp3("no_xing.mp3", 24), "mp3", 4);
}

#[test]
fn an_ogg_vorbis_file_cancels_at_every_progress_step_and_leaves_only_the_input() {
    for name in ["mono-22050.oga", "stereo-tagged.ogg"] {
        let extension_in = name.rsplit('.').next().unwrap();
        every_step_cancels_cleanly(name, &fixture_bytes("ogg-vorbis", name), extension_in, 2);
    }
}
