use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::errors::{refuse, truncated};
use super::header::MemoFlavor;
use crate::read::guard::{charged_read_exact, Budget, Charged, CopiedText};
use crate::IqlebError;

pub(super) const MAX_MEMO_BYTES: u64 = 64 * 1024 * 1024;
const DBT3_BLOCK: u64 = 512;

pub(super) struct Memo {
    file: File,
    table: PathBuf,
    len: u64,
    flavor: MemoFlavor,
    block: u64,
    budget: Budget,
    copied: CopiedText,
}

fn expected_name(table: &Path, extension: &str) -> PathBuf {
    let stem = table.file_stem().unwrap_or_default().to_os_string();
    let mut name = stem;
    name.push(".");
    name.push(extension);
    table.with_file_name(name)
}

pub(super) fn open(table: &Path, flavor: MemoFlavor, budget: Budget) -> Result<Memo, IqlebError> {
    let extension = flavor.extension();
    let upper = extension.to_ascii_uppercase();
    let found = [extension, upper.as_str()]
        .into_iter()
        .map(|ext| expected_name(table, ext))
        .find(|candidate| candidate.is_file());
    let Some(sidecar) = found else {
        let expected = expected_name(table, extension);
        return Err(refuse(
            table,
            format!(
                "its memo fields need the file '{}' beside it, and that file is not there",
                expected
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            ),
        ));
    };
    let mut file = File::open(&sidecar).map_err(|e| IqlebError::io(&sidecar, e))?;
    let len = file
        .metadata()
        .map_err(|e| IqlebError::io(&sidecar, e))?
        .len();
    let mut head = [0u8; 24];
    let got = read_up_to(&mut file, &mut head).map_err(|e| IqlebError::io(&sidecar, e))?;
    let block = match flavor {
        MemoFlavor::Dbt3 => DBT3_BLOCK,
        MemoFlavor::Dbt4 if got >= 22 => u64::from(u16::from_le_bytes([head[20], head[21]])),
        MemoFlavor::Fpt if got >= 8 => u64::from(u16::from_be_bytes([head[6], head[7]])),
        _ => return Err(truncated(&sidecar, "it ends inside its header")),
    };
    if block == 0 {
        return Err(refuse(&sidecar, "its block size is 0"));
    }
    let table_len = table.metadata().map_or(0, |meta| meta.len());
    Ok(Memo {
        copied: CopiedText::new(table, "repeated memo blocks", table_len + len),
        file,
        table: table.to_path_buf(),
        len,
        flavor,
        block,
        budget,
    })
}

fn read_up_to(file: &mut File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        let n = file.read(&mut buf[filled..])?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    Ok(filled)
}

impl Memo {
    fn bad(&self, detail: impl std::fmt::Display) -> IqlebError {
        refuse(&self.table, format!("its memo file is damaged: {detail}"))
    }

    fn take(&mut self, at: u64, bytes: u64) -> Result<Charged<Vec<u8>>, IqlebError> {
        if bytes > MAX_MEMO_BYTES {
            return Err(self.bad(format_args!(
                "a memo of {bytes} bytes is past the {MAX_MEMO_BYTES}-byte limit"
            )));
        }
        if at.saturating_add(bytes) > self.len {
            return Err(self.bad("a memo block reaches past the end of the file"));
        }
        self.copied.add(bytes)?;
        self.file
            .seek(SeekFrom::Start(at))
            .map_err(|e| IqlebError::io(&self.table, e))?;
        charged_read_exact(&mut self.file, &self.budget, "a dBase memo", bytes)
    }

    fn dbt3_length(&mut self, at: u64) -> Result<u64, IqlebError> {
        self.file
            .seek(SeekFrom::Start(at))
            .map_err(|e| IqlebError::io(&self.table, e))?;
        let mut length = 0u64;
        let mut block = [0u8; DBT3_BLOCK as usize];
        while at + length < self.len {
            let got = read_up_to(&mut self.file, &mut block)
                .map_err(|e| IqlebError::io(&self.table, e))?;
            if got == 0 {
                break;
            }
            if let Some(end) = block[..got].iter().position(|&b| b == 0x1A) {
                return Ok(length + end as u64);
            }
            length += got as u64;
            if length > MAX_MEMO_BYTES {
                return Err(self.bad(format_args!(
                    "a memo is past the {MAX_MEMO_BYTES}-byte limit"
                )));
            }
        }
        Ok(length)
    }

    pub(super) fn read(&mut self, number: u64) -> Result<Charged<Vec<u8>>, IqlebError> {
        let at = number.saturating_mul(self.block);
        if at >= self.len {
            return Err(self.bad(format_args!(
                "memo block {number} lies past the end of the file"
            )));
        }
        match self.flavor {
            MemoFlavor::Dbt3 => {
                let length = self.dbt3_length(at)?;
                self.take(at, length)
            }
            MemoFlavor::Dbt4 => {
                let head = self.take(at, 8)?;
                if head[..4] != [0xFF, 0xFF, 0x08, 0x00] {
                    return Err(self.bad(format_args!("block {number} has no memo header")));
                }
                let total = u64::from(u32::from_le_bytes([head[4], head[5], head[6], head[7]]));
                drop(head);
                if total < 8 {
                    return Err(self.bad(format_args!("block {number} declares {total} bytes")));
                }
                self.take(at + 8, total - 8)
            }
            MemoFlavor::Fpt => {
                let head = self.take(at, 8)?;
                let kind = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
                let size = u64::from(u32::from_be_bytes([head[4], head[5], head[6], head[7]]));
                drop(head);
                if kind != 1 {
                    return Err(
                        self.bad(format_args!("block {number} holds binary data, not text"))
                    );
                }
                self.take(at + 8, size)
            }
        }
    }
}
