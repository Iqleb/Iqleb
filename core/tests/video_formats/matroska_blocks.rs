use iqleb_core::video::VideoLimits;

use super::support::read_all;

pub(super) fn element(id: &[u8], body: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.push(0x01);
    out.extend_from_slice(&(body.len() as u64).to_be_bytes()[1..]);
    out.extend_from_slice(body);
    out
}

fn uint(id: &[u8], value: u8) -> Vec<u8> {
    element(id, &[value])
}

pub(super) fn block(track: u8, time: i16, flags: u8, frames: &[u8]) -> Vec<u8> {
    let mut out = vec![0x80 | track];
    out.extend_from_slice(&time.to_be_bytes());
    out.push(flags);
    out.extend_from_slice(frames);
    out
}

fn file() -> Vec<u8> {
    let video = [
        uint(&[0xD7], 1),
        uint(&[0x83], 1),
        element(&[0x86], b"V_VP8"),
        element(&[0xE0], &[uint(&[0xB0], 64), uint(&[0xBA], 48)].concat()),
    ]
    .concat();
    let audio = [
        uint(&[0xD7], 2),
        uint(&[0x83], 2),
        element(&[0x86], b"A_MPEG/L3"),
        element(&[0x23, 0xE3, 0x83], &[0x01, 0x31, 0x2D, 0x00]),
        element(&[0xE1], &uint(&[0x9F], 2)),
    ]
    .concat();
    let tracks = element(
        &[0x16, 0x54, 0xAE, 0x6B],
        &[element(&[0xAE], &video), element(&[0xAE], &audio)].concat(),
    );
    let keyframe = element(&[0xA0], &element(&[0xA1], &block(1, 0, 0, b"key")));
    let delta = element(
        &[0xA0],
        &[
            element(&[0xA1], &block(1, 40, 0, b"delta")),
            element(&[0xFB], &[0xD8]),
            uint(&[0x9B], 40),
        ]
        .concat(),
    );
    let laced = element(
        &[0xA3],
        &block(
            2,
            0,
            0x82,
            &[2, 3, 4, b'a', b'a', b'a', b'b', b'b', b'b', b'b', b'c'],
        ),
    );
    let cluster = element(
        &[0x1F, 0x43, 0xB6, 0x75],
        &[uint(&[0xE7], 0), keyframe, laced, delta].concat(),
    );
    let header = element(
        &[0x1A, 0x45, 0xDF, 0xA3],
        &element(&[0x42, 0x82], b"matroska"),
    );
    [
        header,
        element(&[0x18, 0x53, 0x80, 0x67], &[tracks, cluster].concat()),
    ]
    .concat()
}

#[test]
fn block_groups_take_their_keyframe_flag_from_reference_block_and_laces_split_by_default_duration()
{
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("groups.mkv");
    std::fs::write(&path, file()).unwrap();
    let (_, packets) = read_all(&path, &VideoLimits::default()).unwrap();
    let video: Vec<_> = packets.iter().filter(|p| p.stream == 0).collect();
    assert_eq!(
        video.iter().map(|p| p.keyframe).collect::<Vec<_>>(),
        [true, false]
    );
    assert_eq!(video[1].data, b"delta");
    assert_eq!((video[1].pts, video[1].duration), (Some(40), 40));
    let audio: Vec<_> = packets.iter().filter(|p| p.stream == 1).collect();
    let frames: Vec<&[u8]> = audio.iter().map(|p| p.data.as_slice()).collect();
    assert_eq!(frames, [b"aaa".as_slice(), b"bbbb", b"c"]);
    assert_eq!(
        audio.iter().map(|p| p.pts).collect::<Vec<_>>(),
        [Some(0), Some(20), Some(40)]
    );
}
