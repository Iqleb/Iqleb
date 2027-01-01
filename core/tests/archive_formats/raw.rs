use std::io::Write;

use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};

use super::support::{reseal, Header, Tar};

pub const DOS_HOST: u8 = 0;
pub const UNIX_HOST: u8 = 3;
pub const SYMLINK_MODE: u32 = 0o120777 << 16;
pub const FILE_MODE: u32 = 0o100644 << 16;

pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = Crc::new();
    crc.update(bytes);
    crc.sum()
}

pub fn deflate(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

#[derive(Clone)]
pub struct Member {
    pub name: Vec<u8>,
    pub local_name: Option<Vec<u8>>,
    pub body: Vec<u8>,
    pub method: u16,
    pub crc: u32,
    pub compressed: u32,
    pub size: u32,
    pub flags: u16,
    pub host: u8,
    pub external: u32,
    pub extra: Vec<u8>,
    pub offset: Option<u32>,
}

impl Member {
    pub fn stored(name: &[u8], data: &[u8]) -> Self {
        Self {
            name: name.to_vec(),
            local_name: None,
            body: data.to_vec(),
            method: 0,
            crc: crc32(data),
            compressed: data.len() as u32,
            size: data.len() as u32,
            flags: 0,
            host: UNIX_HOST,
            external: FILE_MODE,
            extra: Vec::new(),
            offset: None,
        }
    }

    pub fn deflated(name: &[u8], data: &[u8]) -> Self {
        let body = deflate(data);
        Self {
            method: 8,
            compressed: body.len() as u32,
            body,
            ..Self::stored(name, data)
        }
    }

    pub fn symlink(name: &[u8], target: &[u8]) -> Self {
        Self {
            external: SYMLINK_MODE,
            ..Self::stored(name, target)
        }
    }
}

#[derive(Default)]
pub struct RawZip {
    pub members: Vec<Member>,
    pub declared_entries: Option<u16>,
    pub directory_offset: Option<u32>,
    pub comment: Vec<u8>,
    pub disk: u16,
}

fn put16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

impl RawZip {
    pub fn with(members: Vec<Member>) -> Self {
        Self {
            members,
            ..Self::default()
        }
    }

    pub fn build(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut offsets = Vec::new();
        for member in &self.members {
            offsets.push(out.len() as u32);
            out.extend_from_slice(b"PK\x03\x04");
            put16(&mut out, 20);
            put16(&mut out, member.flags);
            put16(&mut out, member.method);
            put16(&mut out, 0);
            put16(&mut out, 0x21);
            put32(&mut out, member.crc);
            put32(&mut out, member.compressed);
            put32(&mut out, member.size);
            let name = member.local_name.as_ref().unwrap_or(&member.name);
            put16(&mut out, name.len() as u16);
            put16(&mut out, 0);
            out.extend_from_slice(name);
            out.extend_from_slice(&member.body);
        }
        let start = out.len() as u32;
        for (member, offset) in self.members.iter().zip(&offsets) {
            out.extend_from_slice(b"PK\x01\x02");
            put16(&mut out, u16::from(member.host) << 8 | 63);
            put16(&mut out, 20);
            put16(&mut out, member.flags);
            put16(&mut out, member.method);
            put16(&mut out, 0);
            put16(&mut out, 0x21);
            put32(&mut out, member.crc);
            put32(&mut out, member.compressed);
            put32(&mut out, member.size);
            put16(&mut out, member.name.len() as u16);
            put16(&mut out, member.extra.len() as u16);
            put16(&mut out, 0);
            put16(&mut out, 0);
            put16(&mut out, 0);
            put32(&mut out, member.external);
            put32(&mut out, member.offset.unwrap_or(*offset));
            out.extend_from_slice(&member.name);
            out.extend_from_slice(&member.extra);
        }
        let size = out.len() as u32 - start;
        out.extend_from_slice(b"PK\x05\x06");
        put16(&mut out, self.disk);
        put16(&mut out, 0);
        put16(&mut out, self.members.len() as u16);
        put16(
            &mut out,
            self.declared_entries.unwrap_or(self.members.len() as u16),
        );
        put32(&mut out, size);
        put32(&mut out, self.directory_offset.unwrap_or(start));
        put16(&mut out, self.comment.len() as u16);
        out.extend_from_slice(&self.comment);
        out
    }
}

pub fn zip64_extra(size: u64, compressed: u64) -> Vec<u8> {
    let mut extra = Vec::new();
    put16(&mut extra, 1);
    put16(&mut extra, 16);
    extra.extend_from_slice(&size.to_le_bytes());
    extra.extend_from_slice(&compressed.to_le_bytes());
    extra
}

#[derive(Default, Clone)]
pub struct GzipHeader {
    pub extra: Option<Vec<u8>>,
    pub name: Option<Vec<u8>>,
    pub comment: Option<Vec<u8>>,
}

pub fn gzip_member(data: &[u8], header: &GzipHeader) -> Vec<u8> {
    let mut flags = 0_u8;
    flags |= u8::from(header.extra.is_some()) << 2;
    flags |= u8::from(header.name.is_some()) << 3;
    flags |= u8::from(header.comment.is_some()) << 4;
    let mut out = vec![0x1f, 0x8b, 8, flags, 0, 0, 0, 0, 0, 255];
    if let Some(extra) = &header.extra {
        put16(&mut out, extra.len() as u16);
        out.extend_from_slice(extra);
    }
    for text in [&header.name, &header.comment].into_iter().flatten() {
        out.extend_from_slice(text);
        out.push(0);
    }
    out.extend_from_slice(&deflate(data));
    put32(&mut out, crc32(data));
    put32(&mut out, data.len() as u32);
    out
}

pub fn gzip_split(data: &[u8], pieces: usize) -> Vec<u8> {
    let step = data.len().div_ceil(pieces).max(1);
    data.chunks(step)
        .flat_map(|piece| gzip_member(piece, &GzipHeader::default()))
        .collect()
}

pub fn tar_with_raw_size(name: &[u8], size_field: &[u8; 12]) -> Vec<u8> {
    let mut block = Header::new(name, b'0', 0).block();
    block[124..136].copy_from_slice(size_field);
    reseal(&mut block);
    let mut tar = Tar::default();
    tar.bytes.extend_from_slice(&block);
    tar.bytes.extend_from_slice(&[b'x'; 512]);
    tar.finish()
}
