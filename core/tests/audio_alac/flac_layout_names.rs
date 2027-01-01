use std::path::{Path, PathBuf};

use iqleb_core::OutputFormat;

use crate::audio_formats::support::{run, signal, Depth};
use crate::audio_formats::wav_container::{mask_and_data, masked_wav};

const KEY: &[u8] = b"WAVEFORMATEXTENSIBLE_CHANNEL_MASK=";
const CENTRE_FOUR: u32 = 0x107;
const TWO_FRONT_PAIRS: u32 = 0xFF;

fn wav(dir: &Path, channels: u16, mask: u32) -> PathBuf {
    let data = signal(Depth::S16, usize::from(channels), 2_000);
    masked_wav(dir, channels, Depth::S16, mask, &data)
}

fn named_mask(flac: &Path) -> Option<String> {
    let bytes = std::fs::read(flac).unwrap();
    let at = bytes.windows(KEY.len()).position(|key| key == KEY)?;
    let length = u32::from_le_bytes(bytes[at - 4..at].try_into().unwrap()) as usize;
    Some(String::from_utf8(bytes[at + KEY.len()..at + length].to_vec()).unwrap())
}

#[test]
fn flac_names_the_speakers_of_a_four_or_eight_channel_m4a_file_and_gives_them_back() {
    let dir = tempfile::tempdir().unwrap();
    for (channels, mask, name) in [(4, CENTRE_FOUR, "0x107"), (8, TWO_FRONT_PAIRS, "0xff")] {
        let input = wav(dir.path(), channels, mask);
        let (m4a, flac) = (dir.path().join("a.m4a"), dir.path().join("b.flac"));
        run(&input, &m4a, OutputFormat::M4a).unwrap();
        run(&m4a, &flac, OutputFormat::Flac).unwrap();
        assert_eq!(named_mask(&flac).as_deref(), Some(name), "{channels}");

        let (back, again) = (dir.path().join("c.wav"), dir.path().join("d.m4a"));
        run(&flac, &back, OutputFormat::Wav).unwrap();
        assert_eq!(mask_and_data(&back).0, mask, "{channels}");
        run(&flac, &again, OutputFormat::M4a).unwrap();
        assert!(
            std::fs::read(&again).unwrap() == std::fs::read(&m4a).unwrap(),
            "{channels}"
        );
    }
}

#[test]
fn flac_does_not_name_the_layouts_it_already_means() {
    let dir = tempfile::tempdir().unwrap();
    for (channels, mask) in [
        (3, 0x7),
        (4, 0x33),
        (4, 0),
        (5, 0x37),
        (6, 0x3F),
        (7, 0x13F),
        (7, 0x70F),
        (8, 0x63F),
        (8, 0),
    ] {
        let flac = dir.path().join("a.flac");
        run(&wav(dir.path(), channels, mask), &flac, OutputFormat::Flac).unwrap();
        assert_eq!(named_mask(&flac), None, "{channels} channels, {mask:#x}");
    }
}

fn with_a_speaker_bitmap(name: &str, dir: &Path) -> PathBuf {
    let mut bytes = std::fs::read(fixtures().join(name)).unwrap();
    let at = bytes
        .windows(8)
        .position(|label| label == [0, 0x73, 0, 4, 0, 0, 0, 0])
        .unwrap();
    bytes[at..at + 8].copy_from_slice(&[0, 1, 0, 0, 0, 0, 1, 7]);
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/centre-four")
}

fn assert_the_back_centre_is_kept(source: &Path, dir: &Path) {
    let (wav, m4a) = (dir.join("b.wav"), dir.join("c.m4a"));
    run(source, &wav, OutputFormat::Wav).unwrap();
    assert_eq!(mask_and_data(&wav).0, CENTRE_FOUR, "{source:?}");
    run(source, &m4a, OutputFormat::M4a).unwrap();
}

#[test]
fn a_flac_file_that_ffmpeg_labels_with_a_back_centre_keeps_its_speakers() {
    let dir = tempfile::tempdir().unwrap();
    assert_the_back_centre_is_kept(&fixtures().join("four.flac"), dir.path());
}

#[test]
fn a_flac_stream_copied_out_of_a_video_keeps_the_label_of_a_back_centre() {
    let dir = tempfile::tempdir().unwrap();
    let flac = dir.path().join("a.flac");
    run(&fixtures().join("four.mkv"), &flac, OutputFormat::Flac).unwrap();
    assert_eq!(named_mask(&flac).as_deref(), Some("0x107"));
    assert_the_back_centre_is_kept(&flac, dir.path());
}

#[test]
fn caf_and_aiff_files_whose_bitmap_names_a_back_centre_keep_their_speakers() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["four.caf", "four.aiff"] {
        assert_the_back_centre_is_kept(&with_a_speaker_bitmap(name, dir.path()), dir.path());
    }
}

#[test]
fn caf_and_aiff_files_whose_layout_tag_names_a_back_centre_keep_their_speakers() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["four.caf", "four.aiff"] {
        assert_the_back_centre_is_kept(&fixtures().join(name), dir.path());
    }
}
