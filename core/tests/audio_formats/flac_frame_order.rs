use iqleb_core::OutputFormat;

use super::support::{flac_audio_start, parse_wav, run, signal, wav, Depth};

const BLOCK_BYTES: usize = 4096 * 2;

struct Source {
    dir: tempfile::TempDir,
    head: Vec<u8>,
    frames: Vec<Vec<u8>>,
    data: Vec<u8>,
}

fn source() -> Source {
    let dir = tempfile::tempdir().unwrap();
    let data = signal(Depth::S16, 1, 4096 * 4);
    let input = dir.path().join("src.wav");
    std::fs::write(&input, wav(44_100, 1, Depth::S16, &data)).unwrap();
    let flac = dir.path().join("src.flac");
    run(&input, &flac, OutputFormat::Flac).unwrap();
    let bytes = std::fs::read(&flac).unwrap();
    let audio = flac_audio_start(&bytes);
    let mut starts = Vec::new();
    for at in audio..bytes.len() - 5 {
        if bytes[at..at + 2] == [0xFF, 0xF8] && usize::from(bytes[at + 4]) == starts.len() {
            starts.push(at);
        }
    }
    assert_eq!(starts.len(), 4);
    starts.push(bytes.len());
    Source {
        frames: starts
            .windows(2)
            .map(|w| bytes[w[0]..w[1]].to_vec())
            .collect(),
        head: bytes[..audio].to_vec(),
        dir,
        data,
    }
}

fn decode(source: &Source, order: &[usize], declared: bool) -> Result<Vec<u8>, String> {
    let mut bytes = source.head.clone();
    if !declared {
        bytes[8 + 13] &= 0xF0;
        bytes[8 + 14..8 + 34].fill(0);
    }
    for index in order {
        bytes.extend(&source.frames[*index]);
    }
    let input = source.dir.path().join("in.flac");
    let output = source.dir.path().join("out.wav");
    let _ = std::fs::remove_file(&output);
    std::fs::write(&input, bytes).unwrap();
    match run(&input, &output, OutputFormat::Wav) {
        Ok(_) => Ok(parse_wav(&std::fs::read(&output).unwrap()).data),
        Err(error) => {
            assert_eq!(error.kind(), "read-failed");
            assert!(!output.exists());
            Err(error.to_string())
        }
    }
}

#[test]
fn a_missing_or_repeated_frame_is_refused_without_length_and_checksum() {
    let source = source();
    for order in [&[0, 2, 3][..], &[0, 1, 1, 2, 3], &[0, 2, 1, 3]] {
        let error = decode(&source, order, false).unwrap_err();
        assert!(error.contains("out of order"), "{order:?}: {error}");
    }
}

#[test]
fn a_stream_that_starts_above_zero_still_converts() {
    let source = source();
    assert_eq!(decode(&source, &[0, 1, 2, 3], false).unwrap(), source.data);
    assert_eq!(
        decode(&source, &[1, 2, 3], false).unwrap(),
        source.data[BLOCK_BYTES..]
    );
}
