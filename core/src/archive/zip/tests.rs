use super::{ZipReader, WORK};
use crate::archive::{EntryReader, ReadError};

const SMALL: usize = 64;
const SCALE: usize = 8;

fn seeded_record(count: usize) -> Vec<u8> {
    let name = vec![b'n'; count * 8];
    let extra = b"\x75\x70\x06\x00\x01\0\0\0\0x".repeat(count);
    let mut out = b"PK\x03\x04".to_vec();
    out.extend([0; 26]);
    let start = out.len() as u32;
    out.extend(b"PK\x01\x02\x14\x03");
    out.extend([0; 22]);
    out.extend((name.len() as u16).to_le_bytes());
    out.extend((extra.len() as u16).to_le_bytes());
    out.extend([0; 6]);
    out.extend((0o100644_u32 << 16).to_le_bytes());
    out.extend([0; 4]);
    out.extend([name, extra].concat());
    let length = out.len() as u32 - start;
    out.extend(b"PK\x05\x06\0\0\0\0\x01\0\x01\0");
    out.extend([length.to_le_bytes(), start.to_le_bytes()].concat());
    out.extend([0; 2]);
    out
}

fn read(bytes: &[u8]) -> (u64, Result<(), ReadError>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.zip");
    std::fs::write(&path, bytes).unwrap();
    WORK.set(0);
    let outcome = ZipReader::open(&path).and_then(|mut reader| {
        let mut buffer = [0; 1024];
        while reader.next_entry()?.is_some() {
            while reader.read_body(&mut buffer)? > 0 {}
        }
        Ok(())
    });
    (WORK.get(), outcome)
}

#[test]
fn record_work_is_bounded_by_the_record() {
    let (small, _) = read(&seeded_record(SMALL));
    let (large, outcome) = read(&seeded_record(SCALE * SMALL));
    let bound = SCALE as u64 * small + 4096;
    assert!(small > 0 && large <= bound, "{small} then {large}");
    assert!(outcome.is_ok(), "{outcome:?}");
}
