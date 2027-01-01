use std::path::Path;

use iqleb_core::OutputFormat;

use crate::audio_formats::support::{run, signal, Depth};
use crate::audio_formats::wav_container::{mask_and_data, masked_wav};

const SIDE: u32 = 0x63F;
const FRONT_CENTRES: u32 = 0xFF;

#[test]
fn side_speakers_are_refused_by_name_instead_of_moved_to_the_front() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 8, 2_000);
    for mask in [SIDE, 0] {
        let input = masked_wav(dir.path(), 8, Depth::S16, mask, &data);
        let mut sources = vec![input.clone()];
        for (to, name) in [
            (OutputFormat::Flac, "a.flac"),
            (OutputFormat::Aiff, "a.aiff"),
            (OutputFormat::Au, "a.au"),
            (OutputFormat::Caf, "a.caf"),
        ] {
            let source = dir.path().join(name);
            run(&input, &source, to).unwrap();
            sources.push(source);
        }
        for source in sources {
            let output = dir.path().join("out.m4a");
            let Err(error) = run(&source, &output, OutputFormat::M4a) else {
                panic!("{source:?} with mask {mask:#x} was relabelled");
            };
            let text = error.to_string();
            assert!(
                text.contains("side speakers") && text.contains("ALAC"),
                "{source:?}: {text}"
            );
            assert!(!output.exists(), "{source:?}");
        }
    }
}

#[test]
fn two_front_pairs_keep_their_samples_and_their_label_through_alac() {
    let dir = tempfile::tempdir().unwrap();
    for depth in [Depth::S16, Depth::S24, Depth::S32] {
        let data = signal(depth, 8, 5_000);
        let input = masked_wav(dir.path(), 8, depth, FRONT_CENTRES, &data);
        let (m4a, back) = (dir.path().join("b.m4a"), dir.path().join("c.wav"));
        run(&input, &m4a, OutputFormat::M4a).unwrap();
        run(&m4a, &back, OutputFormat::Wav).unwrap();
        assert_eq!(mask_and_data(&back).0, FRONT_CENTRES, "{depth:?}");
        assert!(mask_and_data(&back).1 == data, "{depth:?}");
    }
}

#[test]
fn files_that_ffmpeg_labels_with_two_front_pairs_keep_their_speakers() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/seven-one");
    let dir = tempfile::tempdir().unwrap();
    let stored: Vec<u8> = (1..=8_i16)
        .flat_map(|channel| (channel * 1_000).to_le_bytes())
        .collect();
    for name in [
        "front.flac",
        "front.caf",
        "front.aiff",
        "front.mkv",
        "front.m4a",
    ] {
        let wav = dir.path().join("a.wav");
        run(&folder.join(name), &wav, OutputFormat::Wav).unwrap();
        let (mask, data) = mask_and_data(&wav);
        assert_eq!(mask, FRONT_CENTRES, "{name}");
        assert_eq!(data[..16], stored, "{name}");
        if name != "front.m4a" {
            let (m4a, back) = (dir.path().join("b.m4a"), dir.path().join("c.wav"));
            run(&folder.join(name), &m4a, OutputFormat::M4a).unwrap();
            run(&m4a, &back, OutputFormat::Wav).unwrap();
            assert!(mask_and_data(&back) == (FRONT_CENTRES, data), "{name}");
        }
    }
}

#[test]
fn a_flac_stream_copied_out_of_a_video_keeps_the_label_of_two_front_pairs() {
    let video = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/seven-one/front.mkv");
    let dir = tempfile::tempdir().unwrap();
    let (flac, wav) = (dir.path().join("a.flac"), dir.path().join("b.wav"));
    run(&video, &flac, OutputFormat::Flac).unwrap();
    run(&flac, &wav, OutputFormat::Wav).unwrap();
    assert_eq!(mask_and_data(&wav).0, FRONT_CENTRES);
}
