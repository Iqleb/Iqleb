use std::path::Path;

use super::*;

#[test]
fn a_tagged_decoder_advances_the_decoder_it_holds() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/m4a/stereo16.m4a");
    let mut bytes = std::fs::read(fixture).unwrap();
    let audio = bytes
        .windows(4)
        .position(|window| window == b"mdat")
        .unwrap()
        + 4;
    bytes[audio..audio + 16].fill(0xFF);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.m4a");
    std::fs::write(&path, bytes).unwrap();
    let mut tagged = Tagged {
        inner: audio::open_decoder(InputFormat::M4a, &path).unwrap(),
        tags: AudioTags::default(),
    };
    assert!(tagged.advance().is_err());
}
