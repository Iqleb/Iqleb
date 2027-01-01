use std::path::{Path, PathBuf};

use iqleb_core::{ConvertOptions, OutputFormat};

use super::support::{
    flac_blocks, mp3_fixture, names, position_of, raw_chunk, run, run_with, signal, wav_with, Depth,
};

const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0 picture";
const PNG: &[u8] = b"\x89PNG\r\n\x1A\n picture";
const WEBP: &[u8] = b"RIFF\x10\0\0\0WEBP picture";
const UNKNOWN: &[u8] = b"picture";

fn id3(mime: &str, picture: &[u8]) -> Vec<u8> {
    let mut frame = vec![0];
    frame.extend(mime.as_bytes());
    frame.extend([0, 3, 0]);
    frame.extend(picture);
    let mut body = b"APIC".to_vec();
    body.extend((frame.len() as u32).to_be_bytes());
    body.extend([0, 0]);
    body.extend(frame);
    let size = body.len() as u32;
    let mut tag = b"ID3\x03\x00\x00".to_vec();
    tag.extend([21, 14, 7, 0].map(|shift| (size >> shift) as u8 & 0x7F));
    tag.extend(body);
    tag
}

fn mp3(dir: &Path, mime: &str, picture: &[u8]) -> PathBuf {
    let path = dir.join("in.mp3");
    let sound = mp3_fixture("no_xing.mp3");
    std::fs::write(&path, [id3(mime, picture), sound].concat()).unwrap();
    path
}

fn flac(dir: &Path, mime: &str, picture: &[u8]) -> PathBuf {
    let wav = dir.join("in.wav");
    let tag = raw_chunk(b"id3 ", &id3(mime, picture));
    let sound = signal(Depth::S16, 1, 500);
    std::fs::write(&wav, wav_with(44_100, 1, Depth::S16, &[tag], &sound)).unwrap();
    let path = dir.join("in.flac");
    run(&wav, &path, OutputFormat::Flac).unwrap();
    std::fs::remove_file(&wav).unwrap();
    path
}

fn stored_cover(path: &Path) -> (u32, Vec<u8>) {
    let bytes = std::fs::read(path).unwrap();
    let data = &bytes[position_of(&bytes, b"covr") + 4..];
    let word = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap());
    assert_eq!(&data[4..8], b"data");
    (word(8), data[16..word(0) as usize].to_vec())
}

#[test]
fn a_cover_is_stored_under_the_type_its_bytes_or_its_media_type_name() {
    for (mime, picture, class) in [
        ("image/jpeg", JPEG, 13),
        ("image/jpg", JPEG, 13),
        ("IMAGE/JPEG", JPEG, 13),
        ("image/png", JPEG, 13),
        ("image/", JPEG, 13),
        ("image/png", PNG, 14),
        ("image/jpeg", PNG, 14),
        ("image/jpg", UNKNOWN, 13),
        ("IMAGE/PNG", UNKNOWN, 14),
        ("image/BMP", UNKNOWN, 27),
    ] {
        for source in [mp3, flac] {
            let dir = tempfile::tempdir().unwrap();
            let input = source(dir.path(), mime, picture);
            let output = dir.path().join("out.m4a");
            let report = run(&input, &output, OutputFormat::M4a).unwrap();
            assert!(report.notes.is_empty(), "{mime}: {:?}", report.notes);
            assert_eq!(stored_cover(&output), (class, picture.to_vec()), "{mime}");
        }
    }
}

#[test]
fn a_cover_of_another_type_is_reported_and_refused_on_loss() {
    for source in [mp3, flac] {
        let dir = tempfile::tempdir().unwrap();
        let input = source(dir.path(), "image/webp", WEBP);
        let output = dir.path().join("out.m4a");
        let refused = run_with(
            &input,
            &output,
            &ConvertOptions {
                to: OutputFormat::M4a,
                fail_on_loss: true,
                ..ConvertOptions::default()
            },
        )
        .unwrap_err();
        assert!(
            refused.to_string().contains("(audioTagsDropped)"),
            "{refused}"
        );
        assert_eq!(names(dir.path()).len(), 1);

        let report = run(&input, &output, OutputFormat::M4a).unwrap();
        assert_eq!(
            report.notes,
            ["1 tag field cannot be stored in MP4 tags and was left out: cover art."]
        );
        assert_eq!(report.note_details[0].columns, ["cover art"]);
        let bytes = std::fs::read(&output).unwrap();
        assert!(!bytes.windows(4).any(|window| window == b"covr"));
    }
}

#[test]
fn flac_keeps_a_cover_of_any_type() {
    let dir = tempfile::tempdir().unwrap();
    let input = mp3(dir.path(), "image/webp", WEBP);
    let output = dir.path().join("out.flac");
    let report = run(&input, &output, OutputFormat::Flac).unwrap();
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    let blocks = flac_blocks(&std::fs::read(&output).unwrap());
    let picture = &blocks.iter().find(|(kind, _)| *kind == 6).unwrap().1;
    assert!(picture.ends_with(WEBP));
}
