use std::path::Path;

use iqleb_core::OutputFormat;

use super::support::run;

fn fixture() -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ogg-vorbis/stereo-tagged.ogg"),
    )
    .unwrap()
}

fn wav_of(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.ogg");
    let output = dir.path().join("out.wav");
    std::fs::write(&input, bytes).unwrap();
    run(&input, &output, OutputFormat::Wav)
        .map(|_| std::fs::read(&output).unwrap())
        .map_err(|error| error.to_string())
}

#[test]
fn zero_bytes_after_the_last_page_change_nothing() {
    let plain = wav_of(&fixture()).unwrap();
    for padding in [1, 3_000, 100_000] {
        let mut padded = fixture();
        padded.resize(padded.len() + padding, 0);
        assert!(wav_of(&padded).unwrap() == plain, "{padding}");
    }
}

#[test]
fn anything_else_after_the_last_page_is_still_refused() {
    for tail in [&[1_u8][..], &[0, 0, 0, b'x']] {
        let mut padded = fixture();
        padded.extend(tail);
        assert!(wav_of(&padded).unwrap_err().contains("chains"), "{tail:?}");
    }
}
