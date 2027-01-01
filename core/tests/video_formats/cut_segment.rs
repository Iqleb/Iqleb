use super::support::{fixture, packets};

pub const SEGMENT_SIZE: std::ops::Range<usize> = 44..52;
const FIRST_CLUSTER_END: usize = 6_381;
pub const UNKNOWN_SIZE: [u8; 8] = [0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];

fn recording() -> Vec<u8> {
    std::fs::read(fixture("mkv-h264-flac.mkv")).unwrap()
}

#[test]
fn a_matroska_file_shorter_than_its_segment_is_refused_between_two_clusters() {
    let whole = recording();
    assert_eq!(
        &whole[FIRST_CLUSTER_END..FIRST_CLUSTER_END + 4],
        b"\x1F\x43\xB6\x75"
    );
    let error = packets(&whole[..FIRST_CLUSTER_END]).unwrap_err();
    assert!(
        error.contains("an element runs past the end of the file"),
        "{error}"
    );
}

#[test]
fn a_segment_of_unknown_length_may_end_between_two_clusters() {
    let mut live = recording();
    live[SEGMENT_SIZE].copy_from_slice(&UNKNOWN_SIZE);
    let all = packets(&live).unwrap();
    let first = packets(&live[..FIRST_CLUSTER_END]).unwrap();
    assert!(first > 0 && first < all);
}

#[test]
fn bytes_after_the_segment_are_accepted() {
    let mut bytes = recording();
    let all = packets(&bytes).unwrap();
    bytes.extend_from_slice(b"\r\n");
    assert_eq!(packets(&bytes), Ok(all));
}
