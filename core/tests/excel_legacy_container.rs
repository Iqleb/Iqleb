pub(crate) use crate::common::xls_book::record;
use std::path::{Path, PathBuf};

pub(crate) const END_OF_CHAIN: u32 = 0xFFFF_FFFE;
const FAT_SECTOR: u32 = 0xFFFF_FFFD;
pub(crate) const FREE: u32 = 0xFFFF_FFFF;
pub(crate) const SECTOR: usize = 512;
const STREAM_FIRST_SECTOR: u32 = 2;
const MIN_STREAM: usize = 4096;

pub(crate) fn bof(substream: u16) -> Vec<u8> {
    let mut body = vec![0u8; 16];
    body[..2].copy_from_slice(&0x0600u16.to_le_bytes());
    body[2..4].copy_from_slice(&substream.to_le_bytes());
    record(0x0809, &body)
}

pub(crate) fn dimensions(rows: u32, columns: u16) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend(0u32.to_le_bytes());
    body.extend(rows.to_le_bytes());
    body.extend(0u16.to_le_bytes());
    body.extend(columns.to_le_bytes());
    body.extend(0u16.to_le_bytes());
    record(0x0200, &body)
}

pub(crate) fn number(row: u16, column: u16) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend(row.to_le_bytes());
    body.extend(column.to_le_bytes());
    body.extend(0u16.to_le_bytes());
    body.extend(1.5f64.to_le_bytes());
    record(0x0203, &body)
}

pub(crate) fn bound_sheet(position: usize, name: &str) -> Vec<u8> {
    let mut body = (position as u32).to_le_bytes().to_vec();
    body.extend([0, 0, name.len() as u8, 0]);
    body.extend(name.as_bytes());
    record(0x0085, &body)
}

pub(crate) fn workbook_with_sheets(names: &[String], sheet_records: &[Vec<u8>]) -> Vec<u8> {
    let global_length = bof(5).len()
        + names
            .iter()
            .map(|name| bound_sheet(0, name).len())
            .sum::<usize>()
        + record(0x000A, &[]).len();
    let mut stream = bof(5);
    for name in names {
        stream.extend(bound_sheet(global_length, name));
    }
    stream.extend(record(0x000A, &[]));
    stream.extend(bof(0x0010));
    for item in sheet_records {
        stream.extend(item);
    }
    stream.extend(record(0x000A, &[]));
    stream.resize(stream.len().max(MIN_STREAM), 0);
    stream
}

pub(crate) fn workbook_stream(sheet_records: &[Vec<u8>]) -> Vec<u8> {
    workbook_with_sheets(&["Data".to_string()], sheet_records)
}

pub(crate) struct Container {
    pub(crate) header: Vec<u8>,
    pub(crate) fat: Vec<u32>,
    pub(crate) directory: Vec<u8>,
    pub(crate) stream: Vec<u8>,
}

pub(crate) fn container(stream: &[u8]) -> Container {
    let mut padded = stream.to_vec();
    padded.resize(padded.len().div_ceil(SECTOR) * SECTOR, 0);
    let sectors = padded.len() / SECTOR;
    let mut fat = vec![FREE; SECTOR / 4];
    fat[0] = FAT_SECTOR;
    fat[1] = END_OF_CHAIN;
    for index in 0..sectors {
        let id = STREAM_FIRST_SECTOR as usize + index;
        fat[id] = if index + 1 == sectors {
            END_OF_CHAIN
        } else {
            id as u32 + 1
        };
    }
    let mut header = vec![0u8; SECTOR];
    header[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    header[24..26].copy_from_slice(&0x003Eu16.to_le_bytes());
    header[26..28].copy_from_slice(&3u16.to_le_bytes());
    header[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes());
    header[30..32].copy_from_slice(&9u16.to_le_bytes());
    header[32..34].copy_from_slice(&6u16.to_le_bytes());
    set_u32(&mut header, 44, 1);
    set_u32(&mut header, 48, 1);
    set_u32(&mut header, 56, 4096);
    set_u32(&mut header, 60, END_OF_CHAIN);
    set_u32(&mut header, 68, END_OF_CHAIN);
    for slot in 0..109 {
        set_u32(&mut header, 76 + slot * 4, if slot == 0 { 0 } else { FREE });
    }
    let mut directory = vec![0u8; SECTOR];
    entry(&mut directory, 0, "Root Entry", 5, END_OF_CHAIN, 0, 1);
    entry(
        &mut directory,
        1,
        "Workbook",
        2,
        STREAM_FIRST_SECTOR,
        padded.len() as u32,
        FREE,
    );
    for slot in 2..4 {
        entry(&mut directory, slot, "", 0, 0, 0, FREE);
    }
    Container {
        header,
        fat,
        directory,
        stream: padded,
    }
}

pub(crate) fn set_u32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn entry(
    directory: &mut [u8],
    slot: usize,
    name: &str,
    kind: u8,
    start: u32,
    size: u32,
    child: u32,
) {
    let base = slot * 128;
    for (index, unit) in name.encode_utf16().enumerate() {
        directory[base + index * 2..base + index * 2 + 2].copy_from_slice(&unit.to_le_bytes());
    }
    let name_bytes = if name.is_empty() {
        0
    } else {
        (name.len() as u16 + 1) * 2
    };
    directory[base + 64..base + 66].copy_from_slice(&name_bytes.to_le_bytes());
    directory[base + 66] = kind;
    directory[base + 67] = 1;
    set_u32(directory, base + 68, FREE);
    set_u32(directory, base + 72, FREE);
    set_u32(directory, base + 76, child);
    set_u32(directory, base + 116, start);
    set_u32(directory, base + 120, size);
}

impl Container {
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut out = self.header.clone();
        for id in &self.fat {
            out.extend(id.to_le_bytes());
        }
        out.extend(&self.directory);
        out.extend(&self.stream);
        out
    }
}

pub(crate) fn valid_workbook() -> Container {
    container(&workbook_stream(&[
        dimensions(2, 1),
        number(0, 0),
        number(1, 0),
    ]))
}

pub(crate) fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}
