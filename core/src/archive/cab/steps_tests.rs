use super::stream::STEPS;
use super::CabReader;
use crate::archive::error::ReadError;
use crate::archive::pipeline::EntryReader;

struct CabSeed(u64);

impl CabSeed {
    fn block(&mut self) -> Vec<u8> {
        let body: Vec<u8> = (0..40)
            .map(|_| {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 7;
                self.0 ^= self.0 << 17;
                self.0 as u8
            })
            .collect();
        let len = (body.len() as u16).to_le_bytes();
        [&[0; 4][..], &len, &len, &body].concat()
    }
}

struct Part {
    first: usize,
    blocks: usize,
    offset: usize,
    size: usize,
}

fn cabinet(blocks: &[Vec<u8>], parts: &[Part]) -> Vec<u8> {
    let files_at = 36 + 8 * parts.len();
    let data_at = files_at + 18 * parts.len();
    let mut out = b"MSCF".to_vec();
    for field in [0, data_at + blocks.concat().len(), 0, files_at, 0] {
        out.extend((field as u32).to_le_bytes());
    }
    out.extend([3, 1]);
    for field in [parts.len(), parts.len(), 0, 0, 0] {
        out.extend((field as u16).to_le_bytes());
    }
    for part in parts {
        let start = data_at + blocks[..part.first].concat().len();
        out.extend((start as u32).to_le_bytes());
        out.extend((part.blocks as u16).to_le_bytes());
        out.extend([0, 0]);
    }
    for (folder, part) in parts.iter().enumerate() {
        out.extend((part.size as u32).to_le_bytes());
        out.extend((part.offset as u32).to_le_bytes());
        out.extend((folder as u16).to_le_bytes());
        out.extend([0; 6]);
        out.extend(b"a\0");
    }
    out.extend(blocks.concat());
    out
}

fn read(bytes: &[u8]) -> (Result<Vec<u8>, ReadError>, u64) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.cab");
    std::fs::write(&path, bytes).unwrap();
    STEPS.with(|steps| steps.set(0));
    let read_all = || {
        let mut reader = CabReader::open(&path)?;
        let mut out = Vec::new();
        while reader.next_entry()?.is_some() {
            let mut buf = [0; 64];
            loop {
                match reader.read_body(&mut buf)? {
                    0 => break,
                    read => out.extend(&buf[..read]),
                }
            }
        }
        Ok(out)
    };
    (read_all(), STEPS.with(std::cell::Cell::get))
}

fn blocks(count: usize) -> Vec<Vec<u8>> {
    let mut seed = CabSeed(7109);
    (0..count).map(|_| seed.block()).collect()
}

#[test]
fn a_seeded_cabinet_takes_steps_in_line_with_the_file() {
    let work = |count: usize| {
        let parts: Vec<Part> = (0..count)
            .map(|_| Part {
                first: 0,
                blocks: count,
                offset: 40 * count - 1,
                size: 1,
            })
            .collect();
        let (result, steps) = read(&cabinet(&blocks(count), &parts));
        assert!(
            matches!(result, Err(ReadError::Damaged(reason)) if reason.ends_with("more data than the file"))
        );
        steps
    };
    let (small, large) = (work(16), work(128));
    assert!(small > 0);
    assert!(large <= small * 9, "{small} {large}");
}

#[test]
fn folders_with_their_own_data_read_to_the_end() {
    let blocks = blocks(6);
    let parts: Vec<Part> = [0, 2, 4]
        .map(|first| Part {
            first,
            blocks: 2,
            offset: 0,
            size: 80,
        })
        .into();
    let expected: Vec<u8> = blocks
        .iter()
        .flat_map(|block| block[8..].to_vec())
        .collect();
    assert_eq!(read(&cabinet(&blocks, &parts)).0.unwrap(), expected);
}
