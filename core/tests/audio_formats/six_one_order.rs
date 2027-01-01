use std::path::Path;

use iqleb_core::OutputFormat;

use super::support::{flac_options, options, run, run_with, signal, Depth};
use super::wav_container::{mask_and_data, masked_wav};

const BACK: u32 = 0x13F;
const SIDE: u32 = 0x70F;
const FRAMES: usize = 5_000;

fn picked(data: &[u8], width: usize, order: [usize; 7]) -> Vec<u8> {
    data.chunks(width * 7)
        .flat_map(|frame| {
            order
                .into_iter()
                .flat_map(|channel| frame[channel * width..][..width].to_vec())
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn a_back_centre_last_wav_is_written_to_flac_in_the_order_flac_defines() {
    let dir = tempfile::tempdir().unwrap();
    for depth in [Depth::U8, Depth::S16, Depth::S24, Depth::S32] {
        let data = signal(depth, 7, FRAMES);
        let input = masked_wav(dir.path(), 7, depth, BACK, &data);
        let (flac, wav) = (dir.path().join("b.flac"), dir.path().join("c.wav"));
        run_with(&input, &flac, &flac_options(1)).unwrap();
        run(&flac, &wav, OutputFormat::Wav).unwrap();
        let expected = picked(&data, depth.bytes(), [0, 1, 2, 3, 6, 4, 5]);
        assert!(mask_and_data(&wav) == (SIDE, expected), "{depth:?}");
    }
}

#[test]
fn a_side_speaker_wav_keeps_its_order_and_its_mask_through_flac_and_wav() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 7, FRAMES);
    let input = masked_wav(dir.path(), 7, Depth::S16, SIDE, &data);
    let (flac, wav) = (dir.path().join("b.flac"), dir.path().join("c.wav"));
    run(&input, &flac, OutputFormat::Flac).unwrap();
    run(&flac, &wav, OutputFormat::Wav).unwrap();
    assert!(mask_and_data(&wav) == (SIDE, data.clone()));
    let mut same = options(OutputFormat::Wav);
    same.audio.channels = Some(7);
    run_with(&input, &wav, &same).unwrap();
    assert!(mask_and_data(&wav) == (SIDE, data));
}

#[test]
fn flac_reaches_formats_without_side_speakers_with_the_back_centre_last() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 7, FRAMES);
    let input = masked_wav(dir.path(), 7, Depth::S16, BACK, &data);
    let flac = dir.path().join("b.flac");
    run(&input, &flac, OutputFormat::Flac).unwrap();
    for (to, name) in [
        (OutputFormat::Aiff, "c.aiff"),
        (OutputFormat::Au, "c.au"),
        (OutputFormat::Caf, "c.caf"),
        (OutputFormat::M4a, "c.m4a"),
    ] {
        let (middle, wav) = (dir.path().join(name), dir.path().join("d.wav"));
        run(&flac, &middle, to).unwrap();
        run(&middle, &wav, OutputFormat::Wav).unwrap();
        assert!(mask_and_data(&wav) == (BACK, data.clone()), "{name}");
        let (again, back) = (dir.path().join("e.flac"), dir.path().join("f.wav"));
        run(&middle, &again, OutputFormat::Flac).unwrap();
        run(&again, &back, OutputFormat::Wav).unwrap();
        let expected = picked(&data, 2, [0, 1, 2, 3, 6, 4, 5]);
        assert!(mask_and_data(&back) == (SIDE, expected), "{name}");
    }
}

fn from_ffmpeg(name: &str, to: OutputFormat) -> (u32, Vec<i16>) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/six-one")
        .join(name);
    let dir = tempfile::tempdir().unwrap();
    let middle = dir.path().join(format!("a.{}", to.extension()));
    run(&source, &middle, to).unwrap();
    let wav = if to == OutputFormat::Wav {
        middle
    } else {
        let wav = dir.path().join("b.wav");
        run(&middle, &wav, OutputFormat::Wav).unwrap();
        wav
    };
    let (mask, data) = mask_and_data(&wav);
    let first = data[..14]
        .chunks(2)
        .map(|sample| i16::from_le_bytes([sample[0], sample[1]]) / 1000)
        .collect();
    (mask, first)
}

#[test]
fn files_that_ffmpeg_labels_keep_their_speakers() {
    let stored = vec![1, 2, 3, 4, 5, 6, 7];
    for name in ["back.flac", "back.caf", "back.aiff", "back.mkv"] {
        assert_eq!(
            from_ffmpeg(name, OutputFormat::Wav),
            (BACK, stored.clone()),
            "{name}"
        );
        if name != "back.flac" && name != "back.mkv" {
            assert_eq!(
                from_ffmpeg(name, OutputFormat::Flac),
                (SIDE, vec![1, 2, 3, 4, 7, 5, 6]),
                "{name}"
            );
        }
    }
    for name in ["side.flac", "side.caf", "side.aiff"] {
        assert_eq!(
            from_ffmpeg(name, OutputFormat::Wav),
            (SIDE, stored.clone()),
            "{name}"
        );
        assert_eq!(
            from_ffmpeg(name, OutputFormat::M4a),
            (BACK, vec![1, 2, 3, 4, 6, 7, 5]),
            "{name}"
        );
    }
    assert_eq!(
        from_ffmpeg("back.mkv", OutputFormat::Flac),
        (BACK, stored),
        "a copied FLAC stream keeps its label"
    );
}
