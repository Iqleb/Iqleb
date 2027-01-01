use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::column_charge::charge_columns;
use super::idl::walk_metadata_region;
use super::schema_depth::{schema_shape, SchemaFault};
use crate::nested::MAX_NESTED_DEPTH;
use crate::{Detail, IqlebError, Ours};

const FOOTER_SIZE: u64 = 8;
const MIN_FILE_SIZE: u64 = 12;
pub(super) const MAGIC: [u8; 4] = *b"PAR1";
const ENCRYPTED_FOOTER_MAGIC: [u8; 4] = *b"PARE";

pub(crate) fn check_footer_metadata(path: &Path, file: &mut File) -> Result<(), IqlebError> {
    let file_len = file.metadata().map_err(|e| IqlebError::io(path, e))?.len();
    if file_len >= MAGIC.len() as u64 {
        let mut head = [0u8; 4];
        file.seek(SeekFrom::Start(0))
            .map_err(|e| IqlebError::io(path, e))?;
        file.read_exact(&mut head)
            .map_err(|e| IqlebError::io(path, e))?;
        let mut tail = [0u8; 4];
        file.seek(SeekFrom::Start(file_len - 4))
            .map_err(|e| IqlebError::io(path, e))?;
        file.read_exact(&mut tail)
            .map_err(|e| IqlebError::io(path, e))?;
        let differing = tail.iter().zip(MAGIC).filter(|(a, b)| *a != b).count();
        if head == MAGIC && (file_len < MIN_FILE_SIZE || differing > 1) {
            return Err(IqlebError::InvalidData {
                path: path.display().to_string(),
                expected: Detail::name("Parquet"),
                detail: Detail::ours(Ours::FileEndsEarly),
            });
        }
    }
    if file_len < FOOTER_SIZE {
        return Ok(());
    }

    let mut trailer = [0u8; FOOTER_SIZE as usize];
    file.seek(SeekFrom::Start(file_len - FOOTER_SIZE))
        .map_err(|e| IqlebError::io(path, e))?;
    file.read_exact(&mut trailer)
        .map_err(|e| IqlebError::io(path, e))?;

    if trailer[4..8] == ENCRYPTED_FOOTER_MAGIC {
        return Err(encrypted_refusal(path));
    }
    if trailer[4..8] != MAGIC {
        return Ok(());
    }

    let metadata_len = u32::from_le_bytes(trailer[0..4].try_into().unwrap()) as u64;
    if FOOTER_SIZE + metadata_len > file_len {
        return Ok(());
    }

    let start = file_len - FOOTER_SIZE - metadata_len;
    let mut metadata = vec![0u8; metadata_len as usize];
    file.seek(SeekFrom::Start(start))
        .map_err(|e| IqlebError::io(path, e))?;
    file.read_exact(&mut metadata)
        .map_err(|e| IqlebError::io(path, e))?;

    match walk_metadata_region(&metadata, true) {
        Ok(false) => match schema_shape(&metadata) {
            Ok(shape) => match shape.fault {
                Some(SchemaFault::TooDeep { column }) => Err(IqlebError::SchemaTooDeep {
                    column,
                    limit: MAX_NESTED_DEPTH,
                }),
                Some(SchemaFault::Inconsistent) => Err(IqlebError::InvalidData {
                    path: path.display().to_string(),
                    expected: Detail::name("Parquet"),
                    detail: Detail::ours(Ours::ParquetFooterDamaged),
                }),
                None => charge_columns(path, &shape),
            },
            Err(_) => Ok(()),
        },
        Ok(true) => Err(encrypted_refusal(path)),
        Err(e) => Err(IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::name("Parquet"),
            detail: Detail::ours(Ours::ParquetFooterOverruns {
                message: e.to_string(),
            }),
        }),
    }
}

fn encrypted_refusal(path: &Path) -> IqlebError {
    IqlebError::DocumentRefused {
        path: path.display().to_string(),
        code: "encrypted",
        stage: "parquet-footer",
        message: "the Parquet file is encrypted; Iqleb reads only unencrypted Parquet, so export an unencrypted copy from the program that wrote it".into(),
    }
}

pub(super) fn read_footer_region(file: &mut File) -> Option<Vec<u8>> {
    let file_len = file.metadata().ok()?.len();
    let mut trailer = [0u8; FOOTER_SIZE as usize];
    file.seek(SeekFrom::Start(file_len.checked_sub(FOOTER_SIZE)?))
        .ok()?;
    file.read_exact(&mut trailer).ok()?;
    if trailer[4..8] != MAGIC {
        return None;
    }
    let metadata_len = u32::from_le_bytes(trailer[0..4].try_into().unwrap()) as u64;
    let start = file_len.checked_sub(FOOTER_SIZE + metadata_len)?;
    let mut metadata = vec![0u8; metadata_len as usize];
    file.seek(SeekFrom::Start(start)).ok()?;
    file.read_exact(&mut metadata).ok()?;
    Some(metadata)
}

pub(crate) fn walk_accepts_bytes(data: &[u8]) -> bool {
    let Some(region) = footer_metadata_region(data) else {
        return false;
    };
    matches!(walk_metadata_region(region, false), Ok(false))
}

pub(super) fn footer_metadata_region(data: &[u8]) -> Option<&[u8]> {
    let file_len = data.len() as u64;
    if file_len < FOOTER_SIZE {
        return None;
    }
    let trailer_start = (file_len - FOOTER_SIZE) as usize;
    let trailer = &data[trailer_start..trailer_start + FOOTER_SIZE as usize];
    if trailer[4..8] != MAGIC {
        return None;
    }
    let metadata_len = u32::from_le_bytes(trailer[0..4].try_into().unwrap()) as u64;
    if FOOTER_SIZE + metadata_len > file_len {
        return None;
    }
    let start = (file_len - FOOTER_SIZE - metadata_len) as usize;
    Some(&data[start..trailer_start])
}
