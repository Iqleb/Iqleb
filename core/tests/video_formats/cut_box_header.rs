use super::support::{fixture, packets};

const SECOND_FRAGMENT: usize = 4_734;

fn fragmented() -> Vec<u8> {
    std::fs::read(fixture("mp4-fragmented.mp4")).unwrap()
}

#[test]
fn a_fragmented_mp4_cut_inside_a_box_header_is_refused() {
    let whole = fragmented();
    assert_eq!(&whole[SECOND_FRAGMENT + 4..SECOND_FRAGMENT + 8], b"moof");
    for kept in 3..8 {
        let error = packets(&whole[..SECOND_FRAGMENT + kept]).unwrap_err();
        assert!(
            error.contains("the MP4 or MOV structure is damaged"),
            "{kept}: {error}"
        );
    }
}

#[test]
fn a_fragmented_mp4_cut_between_two_boxes_still_reads() {
    let whole = fragmented();
    let all = packets(&whole).unwrap();
    let first = packets(&whole[..SECOND_FRAGMENT]).unwrap();
    assert!(first > 0 && first < all);
}

#[test]
fn zero_padding_shorter_than_a_box_header_is_accepted() {
    let whole = fragmented();
    let all = packets(&whole).unwrap();
    for padding in 1..8 {
        let mut padded = whole.clone();
        padded.resize(whole.len() + padding, 0);
        assert_eq!(packets(&padded), Ok(all), "{padding}");
    }
}

#[test]
fn stray_bytes_after_an_mp4_without_fragments_are_accepted() {
    let mut bytes = std::fs::read(fixture("mp4-h264-aac.mp4")).unwrap();
    let all = packets(&bytes).unwrap();
    bytes.extend_from_slice(b"\r\n");
    assert_eq!(packets(&bytes), Ok(all));
}
