use iqleb_core::video::Container;

use super::support::*;

#[test]
fn the_aac_sound_description_ends_with_a_terminator_of_eight_bytes() {
    let remuxed = remux(&fixture("mp4-h264-aac.mp4"), Container::Mov);
    remuxed.result.unwrap();
    let data = std::fs::read(&remuxed.output).unwrap();
    let kind = data.windows(4).position(|part| part == b"wave").unwrap();
    let size = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let end = kind - 4 + size(kind - 4);
    let mut kinds = Vec::new();
    let mut at = kind + 4;
    while at < end {
        assert!(size(at) >= 8, "atom of {} bytes at {at}", size(at));
        kinds.push(data[at + 4..at + 8].to_vec());
        at += size(at);
    }
    assert_eq!(at, end);
    let expected: [&[u8]; 4] = [b"frma", b"mp4a", b"esds", &[0; 4]];
    assert_eq!(kinds, expected);
}
