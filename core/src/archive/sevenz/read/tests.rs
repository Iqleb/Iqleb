use super::*;
use crate::archive::error::Refusal;

const HEADER: usize = 1 << 20;

fn number(value: usize) -> Vec<u8> {
    let mut out = vec![0xff];
    out.extend_from_slice(&(value as u64).to_le_bytes());
    out
}

fn seal(packed: &[u8], header: &[u8]) -> Vec<u8> {
    let mut start = (packed.len() as u64).to_le_bytes().to_vec();
    start.extend_from_slice(&(header.len() as u64).to_le_bytes());
    start.extend_from_slice(&crc32(header).to_le_bytes());
    let mut out = SIGNATURE.to_vec();
    out.extend_from_slice(&[0, 4]);
    out.extend_from_slice(&crc32(&start).to_le_bytes());
    out.extend_from_slice(&start);
    out.extend_from_slice(packed);
    out.extend_from_slice(header);
    out
}

fn padded_header() -> Vec<u8> {
    let mut out = vec![0x01, 0x02, 0x05];
    out.extend(number(HEADER));
    out.extend(vec![0; HEADER]);
    out.extend([0x00, 0x00]);
    out
}

fn stream(size: usize, coder: &[u8]) -> Vec<u8> {
    let mut out = vec![0x06, 0x00, 0x01, 0x09];
    out.extend(number(size));
    out.extend([0x00, 0x07, 0x0b, 0x01, 0x00, 0x01]);
    out.extend_from_slice(coder);
    out.push(0x0c);
    out.extend(number(size));
    out.extend([0x00, 0x00]);
    out
}

fn open(bytes: &[u8], memory: usize) -> Result<SevenZReader, ReadError> {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), bytes).unwrap();
    let limits = ArchiveLimits {
        memory_bytes: Some(memory),
        ..ArchiveLimits::default()
    };
    SevenZReader::open(file.path(), &limits)
}

fn check_bounds(bytes: &[u8], refused: usize, accepted: usize) {
    assert!(matches!(
        open(bytes, refused),
        Err(ReadError::Refused(Refusal::Memory { .. }))
    ));
    assert!(open(bytes, accepted).is_ok());
}

#[test]
fn the_bytes_of_a_plain_header_are_charged() {
    let bytes = seal(&[], &padded_header());
    check_bounds(&bytes, 2 * HEADER, 2 * HEADER + 1000);
}

#[test]
fn the_bytes_of_a_packed_header_and_its_decoder_are_charged() {
    let inner = padded_header();
    let mut outer = vec![0x17];
    outer.extend(stream(inner.len(), &[1, 0]));
    let bytes = seal(&inner, &outer);
    check_bounds(&bytes, 2 * HEADER + 64_000, 2 * HEADER + 70_000);
}

#[test]
fn both_copies_of_coder_properties_stay_charged() {
    let mut coder = vec![0x21, 0];
    coder.extend(number(HEADER));
    coder.extend(vec![0; HEADER]);
    let mut header = vec![0x01, 0x04];
    header.extend(stream(4, &coder));
    header.extend([0x05, 0x01, 0x11, 0x05, 0x00, b'a', 0, 0, 0, 0x00, 0x00]);
    let bytes = seal(&[1; 4], &header);
    check_bounds(&bytes, 4 * HEADER, 4 * HEADER + 3000);
    let reader = open(&bytes, usize::MAX).unwrap();
    assert!(reader.working_set_bytes() >= 2 * HEADER);
}

#[test]
fn what_the_tables_hold_stays_charged_for_the_whole_run() {
    const FILES: usize = 1000;
    let mut header = vec![0x01, 0x04, 0x06, 0x00];
    header.extend(number(FILES));
    header.push(0x09);
    header.extend(vec![0; FILES]);
    header.extend([0x00, 0x07, 0x0b]);
    header.extend(number(FILES));
    header.push(0x00);
    header.extend([1, 1, 0].repeat(FILES));
    header.push(0x0c);
    header.extend(vec![0; FILES]);
    header.extend([0x00, 0x00, 0x05]);
    header.extend(number(FILES));
    header.push(0x11);
    header.extend(number(1 + 4 * FILES));
    header.push(0x00);
    header.extend([b'a', 0, 0, 0].repeat(FILES));
    header.extend([0x00, 0x00]);
    let reader = open(&seal(&[], &header), usize::MAX).unwrap();
    let held = reader.working_set_bytes() - WORKING_BYTES - reader.decoder_bytes;
    assert!((800 * FILES..1100 * FILES).contains(&held), "{held}");
}
