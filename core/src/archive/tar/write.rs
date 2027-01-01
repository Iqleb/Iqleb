use std::io;

use super::header::{padding, put_octal, seal, BLOCK, OCTAL_ID_MAX, OCTAL_SIZE_MAX};
use crate::archive::codec::{Codec, Encoder};
use crate::archive::entry::{Entry, EntryKind, TimeResolution, Timestamp};
use crate::archive::pipeline::{EntryWriter, WriterCaps};
use crate::archive::OutputSink;

const WORKING_BYTES: usize = 320 * 1024;
const PAX_HEADER_NAME: &[u8] = b"././@PaxHeader";

pub struct TarWriter {
    caps: WriterCaps,
    filter: Option<Codec>,
    encoder: Option<Encoder>,
    level: u32,
    written: u64,
}

impl TarWriter {
    pub fn new(gzip: bool) -> Self {
        Self::with_filter(gzip.then_some(Codec::Gzip))
    }

    pub fn with_filter(filter: Option<Codec>) -> Self {
        Self {
            caps: WriterCaps {
                format: super::format_name(filter),
                time: TimeResolution::Nanos,
                time_range: (i64::MIN + 1, i64::MAX),
                modes: true,
                owners: true,
                xattrs: true,
                symlinks: true,
                levels: filter.and_then(Codec::levels),
                stores: filter.is_none(),
                single_entry: false,
            },
            filter,
            encoder: None,
            level: 0,
            written: 0,
        }
    }

    fn emit(&mut self, sink: &mut dyn OutputSink, bytes: &[u8]) -> io::Result<()> {
        match &mut self.encoder {
            Some(encoder) => encoder.emit(sink, bytes),
            None => sink.write_all(bytes),
        }
    }

    fn emit_padded(&mut self, sink: &mut dyn OutputSink, bytes: &[u8]) -> io::Result<()> {
        self.emit(sink, bytes)?;
        self.emit(sink, &[0; BLOCK][..padding(bytes.len() as u64) as usize])
    }
}

fn split_name(name: &[u8]) -> Option<(&[u8], &[u8])> {
    if name.len() <= 100 {
        return Some((&[], name));
    }
    name.iter()
        .enumerate()
        .filter(|(at, byte)| **byte == b'/' && *at <= 155)
        .map(|(at, _)| (&name[..at], &name[at + 1..]))
        .find(|(_, rest)| !rest.is_empty() && rest.len() <= 100)
}

fn needs_utf8_record(text: &[u8]) -> bool {
    !text.is_ascii() && std::str::from_utf8(text).is_ok()
}

fn needs_escape(byte: u8) -> bool {
    byte <= b' ' || byte > b'~' || byte == b'%' || byte == b'='
}

fn pax_record(records: &mut Vec<u8>, key: &[u8], value: &[u8]) {
    let base = key.len() + value.len() + 3;
    let mut len = base + 1;
    while base + len.to_string().len() != len {
        len = base + len.to_string().len();
    }
    records.extend_from_slice(len.to_string().as_bytes());
    records.push(b' ');
    records.extend_from_slice(key);
    records.push(b'=');
    records.extend_from_slice(value);
    records.push(b'\n');
}

fn pax_time(time: Timestamp) -> String {
    let (sign, seconds, nanos) = if time.seconds < 0 && time.nanos > 0 {
        ("-", -(time.seconds + 1), 1_000_000_000 - time.nanos)
    } else if time.seconds < 0 {
        ("-", -time.seconds, 0)
    } else {
        ("", time.seconds, time.nanos)
    };
    if nanos == 0 {
        return format!("{sign}{seconds}");
    }
    let fraction = format!("{nanos:09}");
    format!("{sign}{seconds}.{}", fraction.trim_end_matches('0'))
}

struct Header<'a> {
    name: &'a [u8],
    prefix: &'a [u8],
    flag: u8,
    mode: u32,
    owner: (u64, u64),
    size: u64,
    mtime: u64,
    link: &'a [u8],
}

impl Header<'_> {
    fn block(&self) -> [u8; BLOCK] {
        let mut block = [0_u8; BLOCK];
        let name = &self.name[..self.name.len().min(100)];
        block[..name.len()].copy_from_slice(name);
        put_octal(&mut block[100..108], u64::from(self.mode));
        put_octal(&mut block[108..116], self.owner.0);
        put_octal(&mut block[116..124], self.owner.1);
        put_octal(&mut block[124..136], self.size);
        put_octal(&mut block[136..148], self.mtime);
        block[156] = self.flag;
        let link = &self.link[..self.link.len().min(100)];
        block[157..157 + link.len()].copy_from_slice(link);
        block[257..263].copy_from_slice(b"ustar\0");
        block[263..265].copy_from_slice(b"00");
        put_octal(&mut block[329..337], 0);
        put_octal(&mut block[337..345], 0);
        block[345..345 + self.prefix.len()].copy_from_slice(self.prefix);
        seal(&mut block);
        block
    }
}

impl EntryWriter for TarWriter {
    fn caps(&self) -> &WriterCaps {
        &self.caps
    }

    fn prepare(&mut self, level: Option<u32>) {
        if let Some(codec) = self.filter {
            self.level = level.unwrap_or(codec.default_level());
            self.caps.stores = codec == Codec::Gzip && self.level == 0;
        }
    }

    fn begin(&mut self, _sink: &mut dyn OutputSink, level: Option<u32>) -> io::Result<()> {
        if let Some(codec) = self.filter {
            self.level = level.unwrap_or(codec.default_level());
            self.encoder = Some(Encoder::new(codec, self.level)?);
        }
        Ok(())
    }

    fn start_entry(&mut self, sink: &mut dyn OutputSink, entry: &Entry) -> io::Result<()> {
        let mut name = entry.name.clone();
        let (flag, default_mode, link, size): (u8, u32, &[u8], u64) = match &entry.kind {
            EntryKind::File => (b'0', 0o644, &[], entry.size),
            EntryKind::Directory => {
                if name.last() != Some(&b'/') {
                    name.push(b'/');
                }
                (b'5', 0o755, &[], 0)
            }
            EntryKind::Symlink { target } => (b'2', 0o777, target, 0),
            _ => {
                return Err(crate::error::ours_io(
                    "TAR writes only files, directories and links",
                ))
            }
        };
        let mut records = Vec::new();
        let split = split_name(&name);
        if split.is_none() || needs_utf8_record(&name) {
            pax_record(&mut records, b"path", &name);
        }
        if link.len() > 100 || needs_utf8_record(link) {
            pax_record(&mut records, b"linkpath", link);
        }
        if size > OCTAL_SIZE_MAX {
            pax_record(&mut records, b"size", size.to_string().as_bytes());
        }
        let mtime = match entry.modified {
            Some(time)
                if time.nanos != 0 || time.seconds < 0 || time.seconds as u64 > OCTAL_SIZE_MAX =>
            {
                pax_record(&mut records, b"mtime", pax_time(time).as_bytes());
                time.seconds.clamp(0, OCTAL_SIZE_MAX as i64) as u64
            }
            Some(time) => time.seconds as u64,
            None => 0,
        };
        let (uid, gid) = entry
            .owner
            .map_or((0, 0), |owner| (u64::from(owner.uid), u64::from(owner.gid)));
        for (key, id) in [(&b"uid"[..], uid), (&b"gid"[..], gid)] {
            if id > OCTAL_ID_MAX {
                pax_record(&mut records, key, id.to_string().as_bytes());
            }
        }
        let libarchive = entry
            .xattrs
            .iter()
            .any(|(attribute, _)| attribute.iter().copied().any(needs_escape));
        for (attribute, value) in &entry.xattrs {
            if libarchive {
                let mut key = b"LIBARCHIVE.xattr.".to_vec();
                for &byte in attribute {
                    if needs_escape(byte) {
                        key.extend(format!("%{byte:02X}").bytes());
                    } else {
                        key.push(byte);
                    }
                }
                let encoded = crate::binary::encode(value);
                let base64 = encoded[crate::binary::BASE64_PREFIX.len()..].trim_end_matches('=');
                pax_record(&mut records, &key, base64.as_bytes());
            }
            if !attribute.iter().copied().any(needs_escape) {
                pax_record(
                    &mut records,
                    &[b"SCHILY.xattr.", &attribute[..]].concat(),
                    value,
                );
            }
        }
        if !records.is_empty() {
            let pax = Header {
                name: PAX_HEADER_NAME,
                prefix: &[],
                flag: b'x',
                mode: 0o644,
                owner: (0, 0),
                size: records.len() as u64,
                mtime: 0,
                link: &[],
            }
            .block();
            self.emit(sink, &pax)?;
            self.emit_padded(sink, &records)?;
        }
        let (prefix, short) = split.unwrap_or((&[], &name));
        let block = Header {
            name: short,
            prefix,
            flag,
            mode: entry.mode.unwrap_or(default_mode) & 0o7777,
            owner: (uid.min(OCTAL_ID_MAX), gid.min(OCTAL_ID_MAX)),
            size: size.min(OCTAL_SIZE_MAX),
            mtime,
            link,
        }
        .block();
        self.written = 0;
        self.emit(sink, &block)
    }

    fn write_body(&mut self, sink: &mut dyn OutputSink, bytes: &[u8]) -> io::Result<()> {
        self.written += bytes.len() as u64;
        self.emit(sink, bytes)
    }

    fn finish_entry(&mut self, sink: &mut dyn OutputSink) -> io::Result<()> {
        let fill = padding(self.written) as usize;
        self.emit(sink, &[0; BLOCK][..fill])
    }

    fn finish(&mut self, sink: &mut dyn OutputSink) -> io::Result<()> {
        self.emit(sink, &[0; 2 * BLOCK])?;
        if let Some(encoder) = self.encoder.take() {
            encoder.finish(sink)?;
        }
        Ok(())
    }

    fn working_set_bytes(&self) -> usize {
        WORKING_BYTES
            + self
                .filter
                .map_or(0, |codec| codec.encoder_bytes(self.level))
    }
}
