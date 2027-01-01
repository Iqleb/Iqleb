use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::errors::{refuse, truncated};
use super::pages::decode;
use crate::read::guard::{charged_read_exact, Budget};
use crate::{InputEncoding, IqlebError};

pub(super) const MAX_FIELDS: usize = 2046;
const ACCEPTED_VERSIONS: [u8; 14] = [
    0x02, 0x03, 0x30, 0x31, 0x32, 0x43, 0x63, 0x7B, 0x83, 0x8B, 0x8E, 0xCB, 0xF5, 0xFB,
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum MemoFlavor {
    Dbt3,
    Dbt4,
    Fpt,
}

impl MemoFlavor {
    pub(super) fn extension(self) -> &'static str {
        match self {
            MemoFlavor::Fpt => "fpt",
            MemoFlavor::Dbt3 | MemoFlavor::Dbt4 => "dbt",
        }
    }
}

pub(super) struct RawField {
    pub(super) name: Vec<u8>,
    pub(super) kind: u8,
    pub(super) length: usize,
    pub(super) decimals: u8,
    pub(super) flags: u8,
    pub(super) offset: usize,
}

pub(super) struct Header {
    pub(super) version: u8,
    pub(super) records: u64,
    pub(super) header_len: u64,
    pub(super) record_len: usize,
    pub(super) driver: u8,
    pub(super) fields: Vec<RawField>,
}

impl Header {
    pub(super) fn is_foxpro(&self) -> bool {
        matches!(self.version, 0x30..=0x32)
    }

    pub(super) fn memo_flavor(&self) -> MemoFlavor {
        match self.version {
            0x8B | 0x8E | 0x7B | 0xCB => MemoFlavor::Dbt4,
            0x30 | 0x31 | 0x32 | 0xF5 => MemoFlavor::Fpt,
            _ => MemoFlavor::Dbt3,
        }
    }
}

fn exact<const N: usize>(file: &mut File, path: &Path, what: &str) -> Result<[u8; N], IqlebError> {
    let mut buf = [0u8; N];
    file.read_exact(&mut buf)
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::UnexpectedEof => truncated(path, what),
            _ => IqlebError::io(path, error),
        })?;
    Ok(buf)
}

pub(super) fn read(file: &mut File, path: &Path, budget: &Budget) -> Result<Header, IqlebError> {
    let file_len = file.metadata().map_err(|e| IqlebError::io(path, e))?.len();
    file.seek(SeekFrom::Start(0))
        .map_err(|e| IqlebError::io(path, e))?;
    let fixed = exact::<32>(file, path, "it ends inside the 32-byte header")?;
    let version = fixed[0];
    if !ACCEPTED_VERSIONS.contains(&version) {
        return Err(refuse(
            path,
            format!(
                "its version byte is 0x{version:02X}, which is not a dBase III, IV or 5, FoxPro or Visual FoxPro table"
            ),
        ));
    }
    let records = u64::from(u32::from_le_bytes([fixed[4], fixed[5], fixed[6], fixed[7]]));
    let header_len = u64::from(u16::from_le_bytes([fixed[8], fixed[9]]));
    let record_len = usize::from(u16::from_le_bytes([fixed[10], fixed[11]]));
    let driver = fixed[29];
    if header_len < 33 || header_len > file_len {
        return Err(truncated(
            path,
            format_args!("the header declares {header_len} bytes and the file holds {file_len}"),
        ));
    }
    if record_len == 0 {
        return Err(refuse(path, "its record length is 0"));
    }
    let descriptors = charged_read_exact(file, budget, "a dBase field list", header_len - 32)
        .map_err(|error| match error {
            IqlebError::Io { source, .. } if source.kind() == std::io::ErrorKind::UnexpectedEof => {
                truncated(path, "it ends inside the field list")
            }
            other => other,
        })?;
    let mut fields = Vec::new();
    let mut offset = 1usize;
    let mut at = 0usize;
    loop {
        match descriptors.get(at) {
            None => return Err(refuse(path, "its field list has no terminator")),
            Some(0x0D) => break,
            Some(_) => {}
        }
        let Some(raw) = descriptors.get(at..at + 32) else {
            return Err(refuse(path, "its field list ends inside a descriptor"));
        };
        if fields.len() >= MAX_FIELDS {
            return Err(refuse(
                path,
                format!("it declares more than {MAX_FIELDS} fields"),
            ));
        }
        let name_end = raw[..11].iter().position(|&b| b == 0).unwrap_or(11);
        let length = match raw[11] {
            b'C' => usize::from(u16::from_le_bytes([raw[16], raw[17]])),
            _ => usize::from(raw[16]),
        };
        fields.push(RawField {
            name: raw[..name_end].to_vec(),
            kind: raw[11],
            length,
            decimals: raw[17],
            flags: raw[18],
            offset,
        });
        offset = offset.saturating_add(length);
        at += 32;
    }
    if fields.is_empty() {
        return Err(refuse(path, "it declares no fields"));
    }
    let widths_mismatch = || {
        refuse(
            path,
            format!(
                "its fields need {offset} bytes per record and the header declares {record_len}"
            ),
        )
    };
    if offset > record_len {
        return Err(widths_mismatch());
    }
    let data_end = records
        .checked_mul(record_len as u64)
        .and_then(|bytes| bytes.checked_add(header_len))
        .unwrap_or(u64::MAX);
    if data_end > file_len {
        return Err(truncated(
            path,
            format_args!(
                "the header declares {records} records of {record_len} bytes, which need {} bytes, and the file holds {file_len}",
                if data_end == u64::MAX { "more than 2^64".to_owned() } else { data_end.to_string() }
            ),
        ));
    }
    let tail = file_len - data_end;
    if tail > 1 {
        return Err(refuse(
            path,
            format!(
                "the header declares {records} records but the file holds {tail} more bytes after them"
            ),
        ));
    }
    if tail == 1 {
        file.seek(SeekFrom::Start(data_end))
            .map_err(|e| IqlebError::io(path, e))?;
        let last = exact::<1>(file, path, "it ends after the records")?;
        if last[0] != 0x1A {
            return Err(refuse(
                path,
                format!(
                    "the byte after the last record is 0x{:02X}, not the 0x1A end marker",
                    last[0]
                ),
            ));
        }
    }
    if offset != record_len {
        return Err(widths_mismatch());
    }
    Ok(Header {
        version,
        records,
        header_len,
        record_len,
        driver,
        fields,
    })
}

pub(super) fn field_name(
    path: &Path,
    encoding: InputEncoding,
    raw: &[u8],
    index: usize,
) -> Result<String, IqlebError> {
    let name = decode(encoding, raw).map_err(|byte| {
        refuse(
            path,
            format!(
                "the name of field {} holds byte 0x{byte:02X}, which {encoding} does not define",
                index + 1
            ),
        )
    })?;
    let name = name.trim_end().to_owned();
    Ok(if name.is_empty() {
        format!("column_{}", index + 1)
    } else {
        name
    })
}
