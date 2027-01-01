use super::*;

fn segment(marker: u8, data: &[u8]) -> Vec<u8> {
    let mut out = vec![0xFF, marker];
    out.extend(((data.len() + 2) as u16).to_be_bytes());
    out.extend(data);
    out
}

#[test]
fn walk_visits_each_segment_until_the_scan_and_skips_fill_bytes() {
    let mut bytes = vec![0xFF, SOI];
    bytes.extend(segment(0xE0, b"JFIF\0"));
    bytes.extend([0xFF, 0xFF]);
    bytes.extend(segment(0xFE, b"note"));
    bytes.extend(segment(0xC2, &[8, 0, 1, 0, 1, 1]));
    bytes.extend([0xFF, SOS, 0, 2, 9, 9]);
    let mut seen = Vec::new();
    let mut reader = bytes.as_slice();
    let stop = walk(&mut reader, |marker, data| {
        seen.push((marker, data.len()));
        true
    })
    .unwrap();
    assert_eq!(stop, Stop::StartOfScan);
    assert_eq!(
        seen,
        [
            (Marker::App(0), 5),
            (Marker::Comment, 4),
            (Marker::StartOfFrame(0xC2), 6)
        ]
    );
    assert_eq!(reader, &[0, 2, 9, 9]);
}

#[test]
fn walk_refuses_a_missing_start_and_a_short_length() {
    assert!(walk(&mut [0u8, 1].as_slice(), |_, _| true).is_err());
    let short = [0xFF, SOI, 0xFF, 0xE1, 0, 1];
    assert!(walk(&mut short.as_slice(), |_, _| true).is_err());
    let cut = [0xFF, SOI, 0xFF, 0xE1, 0, 9, 1];
    assert!(walk(&mut cut.as_slice(), |_, _| true).is_err());
}

#[test]
fn huffman_arithmetic_and_reserved_markers_are_not_frames() {
    for byte in [0xC4, 0xC8, 0xCC] {
        assert_eq!(Marker::of(byte), Marker::Other(byte));
    }
    for byte in [0xC0, 0xC1, 0xC2, 0xC3, 0xC9, 0xCF] {
        assert_eq!(Marker::of(byte), Marker::StartOfFrame(byte));
    }
    for byte in 0..=u8::MAX {
        assert_eq!(Marker::of(byte).byte(), byte);
    }
}
