use iqleb_core::video::{Packet, VideoLimits};

use super::support::{fixture, read_all};

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn with_offsets_earlier_by(earlier: u32) -> Vec<u8> {
    let mut bytes = std::fs::read(fixture("mp4-fragmented.mp4")).unwrap();
    let runs: Vec<usize> = bytes
        .windows(4)
        .enumerate()
        .filter_map(|(at, name)| (name == b"trun").then_some(at + 4))
        .collect();
    for run in runs {
        let flags = word(&bytes, run) & 0x00FF_FFFF;
        if flags & 0x800 == 0 {
            continue;
        }
        bytes[run] = 1;
        let header = 8 + 4 * (flags & 0x5).count_ones() as usize;
        let stride = 4 * (flags & 0xF00).count_ones() as usize;
        for sample in 0..word(&bytes, run + 4) as usize {
            let at = run + header + (sample + 1) * stride - 4;
            let moved = word(&bytes, at).wrapping_sub(earlier);
            bytes[at..at + 4].copy_from_slice(&moved.to_be_bytes());
        }
    }
    bytes
}

fn video(bytes: &[u8]) -> Vec<Packet> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.mp4");
    std::fs::write(&path, bytes).unwrap();
    let (_, packets) = read_all(&path, &VideoLimits::default()).unwrap();
    packets.into_iter().filter(|p| p.stream == 0).collect()
}

#[test]
fn negative_offsets_keep_presentation_times_and_move_decode_times_earlier() {
    let plain = video(&std::fs::read(fixture("mp4-fragmented.mp4")).unwrap());
    let earlier = plain
        .iter()
        .map(|packet| packet.pts.unwrap() - packet.dts.unwrap())
        .max()
        .unwrap();
    assert!(earlier > 0);
    let moved = video(&with_offsets_earlier_by(u32::try_from(earlier).unwrap()));
    assert_eq!(plain.len(), moved.len());
    for (before, after) in plain.iter().zip(&moved) {
        assert_eq!(after.pts, before.pts.map(|at| at - earlier));
        assert!(after.dts <= after.pts, "{:?} {:?}", after.dts, after.pts);
    }
    assert!(moved.windows(2).all(|pair| pair[0].dts < pair[1].dts));
}
