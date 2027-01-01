use crate::support::{ensure, with_conversions, word, Rng};
use iqleb_core::OutputFormat;
use std::io::Write;
use std::path::{Path, PathBuf};

const MEMBERS: u32 = 64;
const MEMBER_BYTES: usize = 16 * 1024;
const BLOCK: usize = 512;

pub fn archive_tar() -> PathBuf {
    ensure("archive.tar", write_tar)
}

pub fn archive_fixtures() -> Vec<(&'static str, PathBuf)> {
    with_conversions("tar", archive_tar(), "archive", &archive_targets())
}

pub fn archive_targets() -> [OutputFormat; 3] {
    [OutputFormat::Zip, OutputFormat::Tar, OutputFormat::TarGz]
}

fn header(name: &str, size: usize) -> [u8; BLOCK] {
    let mut block = [0u8; BLOCK];
    let mut field = |at: usize, value: &[u8]| block[at..at + value.len()].copy_from_slice(value);
    field(0, name.as_bytes());
    field(100, b"0000644\0");
    field(108, b"0000000\0");
    field(116, b"0000000\0");
    field(124, format!("{size:011o}\0").as_bytes());
    field(136, b"00000000000\0");
    field(148, b"        ");
    field(156, b"0");
    field(257, b"ustar\x0000");
    let checksum: u32 = block.iter().map(|&byte| u32::from(byte)).sum();
    block[148..156].copy_from_slice(format!("{checksum:06o}\0 ").as_bytes());
    block
}

fn write_tar(path: &Path) {
    let mut out = crate::support::create(path);
    let mut rng = Rng::new(19);
    for member in 0..MEMBERS {
        let mut body = Vec::with_capacity(MEMBER_BYTES + 8);
        while body.len() < MEMBER_BYTES {
            body.extend(word(&mut rng).as_bytes());
            body.push(b' ');
        }
        body.truncate(MEMBER_BYTES);
        body.resize(MEMBER_BYTES.next_multiple_of(BLOCK), 0);
        out.write_all(&header(
            &format!("folder-{}/file-{member}.txt", member % 8),
            MEMBER_BYTES,
        ))
        .and_then(|()| out.write_all(&body))
        .expect("write tar member");
    }
    out.write_all(&[0; 2 * BLOCK])
        .and_then(|()| out.flush())
        .expect("finish tar");
}
