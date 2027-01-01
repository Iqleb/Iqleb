use std::path::Path;

use iqleb_core::OutputFormat;

use super::support::{options, run, run_with, signal, Depth};
use super::wav_container::{mask_and_data, masked_wav};

const SEVEN_ZERO: u32 = 0x637;
const SEVEN_ZERO_FRONT: u32 = 0xF7;
const BACK: u32 = 0x13F;
const SIDE: u32 = 0x70F;

#[test]
fn seven_named_speakers_keep_their_samples_and_their_mask_through_flac() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 7, 5_000);
    for mask in [SEVEN_ZERO, SEVEN_ZERO_FRONT] {
        let input = masked_wav(dir.path(), 7, Depth::S16, mask, &data);
        let (flac, wav) = (dir.path().join("b.flac"), dir.path().join("c.wav"));
        run(&input, &flac, OutputFormat::Flac).unwrap();
        run(&flac, &wav, OutputFormat::Wav).unwrap();
        assert!(mask_and_data(&wav) == (mask, data.clone()), "{mask:#x}");
    }
}

#[test]
fn a_wav_output_with_another_rate_keeps_the_mask() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 7, 5_000);
    for mask in [SEVEN_ZERO, SEVEN_ZERO_FRONT, BACK, SIDE] {
        let input = masked_wav(dir.path(), 7, Depth::S16, mask, &data);
        let output = dir.path().join("b.wav");
        let mut slower = options(OutputFormat::Wav);
        slower.audio.sample_rate = Some(24_000);
        run_with(&input, &output, &slower).unwrap();
        assert_eq!(mask_and_data(&output).0, mask);
    }
}

#[test]
fn outputs_without_a_label_keep_the_order_of_the_samples() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 7, 5_000);
    let input = masked_wav(dir.path(), 7, Depth::S16, SEVEN_ZERO, &data);
    for (to, name) in [
        (OutputFormat::Aiff, "b.aiff"),
        (OutputFormat::Au, "b.au"),
        (OutputFormat::Caf, "b.caf"),
    ] {
        let (middle, wav) = (dir.path().join(name), dir.path().join("c.wav"));
        run(&input, &middle, to).unwrap();
        run(&middle, &wav, OutputFormat::Wav).unwrap();
        assert!(mask_and_data(&wav) == (BACK, data.clone()), "{name}");
    }
}

#[test]
fn alac_refuses_seven_speakers_without_a_subwoofer_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 7, 2_000);
    for mask in [SEVEN_ZERO, SEVEN_ZERO_FRONT] {
        let input = masked_wav(dir.path(), 7, Depth::S16, mask, &data);
        let output = dir.path().join("b.m4a");
        let Err(error) = run(&input, &output, OutputFormat::M4a) else {
            panic!("{mask:#x} was relabelled as 6.1");
        };
        let text = error.to_string();
        assert!(text.contains("ALAC") && text.contains("6.1"), "{text}");
        assert!(!output.exists());
    }
}

#[test]
fn a_mask_that_does_not_name_seven_speakers_is_read_as_six_one() {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 7, 2_000);
    for mask in [0, 0x63F, 0x37] {
        let input = masked_wav(dir.path(), 7, Depth::S16, mask, &data);
        let (m4a, wav) = (dir.path().join("b.m4a"), dir.path().join("c.wav"));
        run(&input, &m4a, OutputFormat::M4a).unwrap();
        run(&m4a, &wav, OutputFormat::Wav).unwrap();
        assert!(mask_and_data(&wav) == (BACK, data.clone()), "{mask:#x}");
    }
}

#[test]
fn files_that_ffmpeg_labels_as_seven_zero_keep_their_speakers() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/seven-zero");
    let dir = tempfile::tempdir().unwrap();
    let stored: Vec<u8> = (1..=7_i16)
        .flat_map(|channel| (channel * 1_000).to_le_bytes())
        .collect();
    for name in ["seven.flac", "seven.caf", "seven.aiff", "seven.mkv"] {
        let (flac, wav) = (dir.path().join("a.flac"), dir.path().join("b.wav"));
        if name != "seven.flac" {
            run(&folder.join(name), &flac, OutputFormat::Flac).unwrap();
            run(&flac, &wav, OutputFormat::Wav).unwrap();
            let (mask, data) = mask_and_data(&wav);
            assert_eq!((mask, &data[..14]), (SEVEN_ZERO, &stored[..]), "{name}");
        }
        run(&folder.join(name), &wav, OutputFormat::Wav).unwrap();
        let (mask, data) = mask_and_data(&wav);
        assert_eq!((mask, &data[..14]), (SEVEN_ZERO, &stored[..]), "{name}");
    }
}
