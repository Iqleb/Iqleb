use iqleb_core::{convert, ConvertOptions, OutputFormat};

use super::support::*;

const FIXTURE: &str = "mp4-h264-flac.mp4";
const INFO_AFTER_TAG: usize = 4 + 4 + 4;
const TOTAL_AT: usize = 13;

fn declared(info: &[u8]) -> u64 {
    let field: [u8; 5] = info[TOTAL_AT..TOTAL_AT + 5].try_into().unwrap();
    field.iter().enumerate().fold(0, |total, (at, byte)| {
        let byte = if at == 0 { byte & 0x0F } else { *byte };
        total << 8 | u64::from(byte)
    })
}

fn source_declaring(total: u64) -> (tempfile::TempDir, std::path::PathBuf, u64) {
    let mut bytes = std::fs::read(fixture(FIXTURE)).unwrap();
    let tag = bytes.windows(4).position(|at| at == b"dfLa").unwrap();
    let info = &mut bytes[tag + INFO_AFTER_TAG..];
    let held = declared(info);
    let low = (total as u32).to_be_bytes();
    info[TOTAL_AT] &= 0xF0;
    info[TOTAL_AT + 1..TOTAL_AT + 5].copy_from_slice(&low);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.mp4");
    std::fs::write(&path, bytes).unwrap();
    (dir, path, held)
}

fn converted(input: &std::path::Path, to: OutputFormat) -> Vec<u8> {
    let output = input.with_extension(to.extension());
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).unwrap();
    std::fs::read(output).unwrap()
}

fn info_of(flac: &[u8]) -> &[u8] {
    &flac[8..8 + 34]
}

#[test]
fn a_copy_declares_the_samples_its_frames_hold() {
    let (_dir, input, held) = source_declaring(0x00FF_0000);
    let output = converted(&input, OutputFormat::Flac);
    assert_eq!(declared(info_of(&output)), held);
    assert_eq!(&info_of(&output)[18..], [0; 16]);
}

#[test]
fn a_header_that_already_matches_keeps_its_length_and_checksum() {
    let source = std::fs::read(fixture(FIXTURE)).unwrap();
    let tag = source.windows(4).position(|at| at == b"dfLa").unwrap();
    let info = &source[tag + INFO_AFTER_TAG..][..34];
    let done = extract(FIXTURE, OutputFormat::Flac);
    done.result.unwrap();
    assert_eq!(info_of(&std::fs::read(done.output).unwrap()), info);
}

#[test]
fn a_header_with_too_many_samples_does_not_stop_a_decode() {
    let (_dir, input, held) = source_declaring(0x00FF_0000);
    let wav = converted(&input, OutputFormat::Wav);
    let data = wav.windows(4).position(|at| at == b"data").unwrap();
    let length = u32::from_le_bytes(wav[data + 4..data + 8].try_into().unwrap());
    let format = wav.windows(4).position(|at| at == b"fmt ").unwrap() + 8;
    let field =
        |at: usize| u16::from_le_bytes(wav[format + at..format + at + 2].try_into().unwrap());
    let channels = field(2);
    let bytes = field(14) / 8;
    assert_eq!(u64::from(length) / u64::from(channels * bytes), held);
}
