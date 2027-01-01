use iqleb_core::audio::{open_mp3, CodecError};
use iqleb_core::{inspect, OutputFormat};

use super::support::{names, run};

fn free_format_mp3() -> Vec<u8> {
    let mut bytes = Vec::new();
    for _ in 0..4 {
        bytes.extend_from_slice(&[0xFF, 0xFB, 0x00, 0x00]);
        bytes.extend_from_slice(&[0x55; 417 - 4]);
    }
    bytes
}

#[test]
fn convert_refuses_a_free_format_mp3_by_name_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("free.mp3");
    std::fs::write(&input, free_format_mp3()).unwrap();
    let output = dir.path().join("out.wav");
    let error = run(&input, &output, OutputFormat::Wav).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
    assert!(error.to_string().contains("free-format MP3"), "{error}");
    assert!(!output.exists());
    assert_eq!(names(dir.path()), ["free.mp3"]);
}

#[test]
fn inspect_refuses_a_free_format_mp3_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("free.mp3");
    std::fs::write(&input, free_format_mp3()).unwrap();
    let error = inspect(&input, None).unwrap_err();
    assert_eq!(error.kind(), "read-failed");
    assert!(error.to_string().contains("free-format MP3"), "{error}");
}

#[test]
fn opening_a_free_format_mp3_is_an_unsupported_codec_error() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("free.mp3");
    std::fs::write(&input, free_format_mp3()).unwrap();
    match open_mp3(&input).err().unwrap() {
        CodecError::Unsupported(message) => {
            assert!(message.contains("free-format MP3"), "{message}")
        }
        other => panic!("{other}"),
    }
}
