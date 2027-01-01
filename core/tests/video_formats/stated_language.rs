use iqleb_core::video::{Container, StreamKind, VideoLimits};

use super::support::*;

fn stated(source: &str, language: u16) -> (tempfile::TempDir, std::path::PathBuf) {
    let mut bytes = std::fs::read(fixture(source)).unwrap();
    let headers: Vec<usize> = (0..bytes.len() - 4)
        .filter(|at| &bytes[*at..at + 4] == b"mdhd")
        .collect();
    assert!(!headers.is_empty());
    for at in headers {
        assert_eq!(bytes[at + 4], 0);
        bytes[at + 24..at + 26].copy_from_slice(&language.to_be_bytes());
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.mov");
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn sound_language(path: &std::path::Path) -> Option<String> {
    let (info, _) = read_all(path, &VideoLimits::default()).unwrap();
    let index = first_of(&info, StreamKind::Audio).unwrap();
    info.streams[index].config.language.clone()
}

#[test]
fn a_quicktime_language_number_reads_as_its_language() {
    for (number, expected) in [
        (0, "eng"),
        (12, "ara"),
        (94, "epo"),
        (128, "cym"),
        (150, "aze"),
        (0x1A41, "fra"),
    ] {
        let (_dir, path) = stated("mov-mpeg4-alac.mov", number);
        assert_eq!(sound_language(&path).as_deref(), Some(expected), "{number}");
    }
}

#[test]
fn a_quicktime_language_number_without_a_name_reads_as_none() {
    for number in [95, 127, 151, 0x3FF, 0x55C4, 0x7FFF] {
        let (_dir, path) = stated("mov-mpeg4-alac.mov", number);
        assert_eq!(sound_language(&path), None, "{number}");
    }
}

#[test]
fn an_mp4_does_not_use_quicktime_language_numbers() {
    let (_dir, path) = stated("mp4-h264-aac.mp4", 12);
    assert_eq!(sound_language(&path), None);
}

#[test]
fn a_quicktime_language_is_kept_in_mkv_and_mov_output() {
    let (_dir, path) = stated("mov-mpeg4-alac.mov", 12);
    for target in [Container::Mkv, Container::Mov] {
        let remuxed = remux(&path, target);
        remuxed.result.unwrap();
        let language = sound_language(&remuxed.output);
        assert_eq!(language.as_deref(), Some("ara"), "{target:?}");
    }
}
