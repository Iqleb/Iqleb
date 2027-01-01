use std::io::{Read, Write};
use std::path::Path;

pub fn central_header(bytes: &[u8], member: &str) -> usize {
    let mut at = 0;
    while let Some(found) = bytes[at..]
        .windows(4)
        .position(|window| window == b"PK\x01\x02")
    {
        at += found;
        let length = u16::from_le_bytes([bytes[at + 28], bytes[at + 29]]) as usize;
        if &bytes[at + 46..at + 46 + length] == member.as_bytes() {
            return at;
        }
        at += 4;
    }
    panic!("{member} has no central directory entry");
}

pub fn wrong_crc(bytes: &[u8], member: &str) -> Vec<u8> {
    let mut damaged = bytes.to_vec();
    let central = central_header(bytes, member);
    let local = u32::from_le_bytes(bytes[central + 42..central + 46].try_into().unwrap()) as usize;
    for at in [central + 16, local + 14] {
        damaged[at] ^= 0x5a;
    }
    damaged
}

pub fn zip_with(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(body).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

pub fn zip_part(package: &Path, name: &str) -> String {
    let file = std::fs::File::open(package).expect("open package");
    let mut archive = zip::ZipArchive::new(file).expect("ZIP package");
    let mut text = String::new();
    archive
        .by_name(name)
        .unwrap_or_else(|_| panic!("{name} in the package"))
        .read_to_string(&mut text)
        .expect("UTF-8 part");
    text
}
