use iqleb_core::video::{Codec, VideoLimits};

use super::matroska_blocks::{block, element};
use super::support::read_all;

const CONFIG: [u8; 24] = [
    0, 0, 16, 0, 0, 24, 40, 10, 14, 2, 0, 0, 0, 0, 96, 4, 0, 35, 40, 0, 0, 0, 187, 128,
];

fn read(private: &[u8]) -> Vec<u8> {
    let entry = [
        element(&[0xD7], &[1]),
        element(&[0x83], &[2]),
        element(&[0x86], b"A_ALAC"),
        element(&[0x63, 0xA2], private),
        element(&[0xE1], &element(&[0x9F], &[2])),
    ]
    .concat();
    let cluster = [
        element(&[0xE7], &[0]),
        element(&[0xA3], &block(1, 0, 0x80, b"sound")),
    ]
    .concat();
    let segment = [
        element(&[0x16, 0x54, 0xAE, 0x6B], &element(&[0xAE], &entry)),
        element(&[0x1F, 0x43, 0xB6, 0x75], &cluster),
    ]
    .concat();
    let kind = element(&[0x42, 0x82], b"matroska");
    let file = [
        element(&[0x1A, 0x45, 0xDF, 0xA3], &kind),
        element(&[0x18, 0x53, 0x80, 0x67], &segment),
    ]
    .concat();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.mkv");
    std::fs::write(&path, file).unwrap();
    let (info, _) = read_all(&path, &VideoLimits::default()).unwrap();
    assert_eq!(info.streams[0].codec, Codec::Alac);
    info.streams[0].config.codec_private.clone()
}

#[test]
fn alac_settings_are_taken_out_of_their_quicktime_atoms() {
    let atom = [b"\0\0\0\x24alac\0\0\0\0".as_slice(), &CONFIG].concat();
    let from_mkvmerge = [
        b"frmaalac".as_slice(),
        &atom,
        b"\0\0\0\x18chan\0\0\0\0\0\x65\0\x02\0\0\0\0\0\0\0\0",
    ]
    .concat();
    let whole = [b"\0\0\0\x0C".as_slice(), &from_mkvmerge].concat();
    for private in [atom, from_mkvmerge, whole] {
        assert_eq!(read(&private), CONFIG);
    }
}

#[test]
fn bare_or_cut_alac_settings_stay_as_they_are() {
    assert_eq!(read(&CONFIG), CONFIG);
    let cut = [b"\0\0\0\x24alac\0\0\0\0".as_slice(), &CONFIG[..23]].concat();
    assert_eq!(read(&cut), cut);
}
