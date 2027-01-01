#[path = "support/gif_fixtures.rs"]
mod gif_fixtures;

use gif_fixtures::{frames_read, lzw};

const TRUNCATED: &str = "the file is truncated or empty";
const CONTROL: [u8; 8] = [0x21, 0xF9, 4, 0, 10, 0, 0, 0];

fn plain_text() -> Vec<u8> {
    let mut block = vec![0x21, 0x01, 12];
    block.extend([0, 0, 0, 0, 8, 0, 8, 0, 1, 1, 0, 0]);
    block.extend([2, b'h', b'i', 0]);
    block
}

fn comment() -> Vec<u8> {
    let mut block = vec![0x21, 0xFE, 2];
    block.extend(b"hi");
    block.push(0);
    block
}

fn application() -> Vec<u8> {
    let mut block = vec![0x21, 0xFF, 11];
    block.extend(b"XMP DataXMP");
    block.extend([2, 1, 2, 0]);
    block
}

fn unknown() -> Vec<u8> {
    vec![0x21, 0x77, 2, 1, 2, 0]
}

fn frame(index: u8) -> Vec<u8> {
    let mut bytes = CONTROL.to_vec();
    bytes.extend([0x2C, 0, 0, 0, 0, 8, 0, 8, 0, 0, 8]);
    for chunk in lzw(&[index; 64]).chunks(20) {
        bytes.push(chunk.len() as u8);
        bytes.extend(chunk);
    }
    bytes.push(0);
    bytes
}

fn head() -> Vec<u8> {
    let mut bytes = b"GIF89a\x08\x00\x08\x00\xF7\x00\x00".to_vec();
    bytes.extend(vec![0; 768]);
    bytes
}

fn read(bytes: &[u8]) -> Result<usize, String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("probe.gif");
    std::fs::write(&path, bytes).unwrap();
    frames_read(&path)
}

fn with_tail(tail: &[u8]) -> Vec<u8> {
    let mut bytes = head();
    bytes.extend(frame(1));
    bytes.extend(frame(2));
    bytes.extend(CONTROL);
    bytes.extend(tail);
    bytes
}

#[test]
fn a_cut_anywhere_in_a_gif_ending_with_a_graphic_control_and_plain_text_extension_is_refused_except_at_block_ends(
) {
    let mut bytes = head();
    let mut accepted = Vec::new();
    for part in [frame(1), frame(2)] {
        bytes.extend(part);
        accepted.push((bytes.len(), accepted.len() + 1));
    }
    bytes.extend(CONTROL);
    bytes.extend(plain_text());
    accepted.push((bytes.len(), 2));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cut.gif");
    for cut in 1..=bytes.len() {
        std::fs::write(&path, &bytes[..cut]).unwrap();
        let expected = accepted
            .iter()
            .find(|(end, _)| *end == cut)
            .map_or(Err(TRUNCATED.to_string()), |&(_, frames)| Ok(frames));
        assert_eq!(frames_read(&path), expected, "cut {cut}");
    }
}

#[test]
fn a_plain_text_extension_with_its_trailer_converts_all_frames() {
    let mut bytes = with_tail(&plain_text());
    bytes.push(0x3B);
    assert_eq!(read(&bytes), Ok(2));
}

#[test]
fn a_graphic_control_extension_followed_by_a_complete_other_extension_is_still_refused() {
    for tail in [comment(), application(), unknown()] {
        assert_eq!(read(&with_tail(&tail)), Err(TRUNCATED.to_string()));
    }
}

#[test]
fn a_plain_text_extension_followed_by_a_comment_is_accepted_without_a_trailer() {
    let mut tail = plain_text();
    tail.extend(comment());
    assert_eq!(read(&with_tail(&tail)), Ok(2));
}

#[test]
fn a_plain_text_extension_after_a_frame_without_a_control_extension_is_accepted_without_a_trailer()
{
    let mut bytes = head();
    bytes.extend(frame(1));
    bytes.extend(plain_text());
    assert_eq!(read(&bytes), Ok(1));
}
