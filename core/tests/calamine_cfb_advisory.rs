use crate::common::error_fields::refuse;
use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};

use calamine::{Reader, Xls};
use iqleb_core::OutputFormat;

const SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
const SECTOR: usize = 512;
const FREE: u32 = 0xFFFF_FFFF;
const FAT_SECTOR_MARK: u32 = 0xFFFF_FFFD;
const END_OF_CHAIN: u32 = 0xFFFF_FFFE;

fn put_u32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn header() -> Vec<u8> {
    let mut bytes = vec![0; SECTOR];
    bytes[..8].copy_from_slice(&SIGNATURE);
    bytes[24..26].copy_from_slice(&0x3Eu16.to_le_bytes());
    bytes[26..28].copy_from_slice(&3u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes());
    bytes[30..32].copy_from_slice(&9u16.to_le_bytes());
    bytes[32..34].copy_from_slice(&6u16.to_le_bytes());
    put_u32(&mut bytes, 48, END_OF_CHAIN);
    put_u32(&mut bytes, 56, 4096);
    put_u32(&mut bytes, 60, END_OF_CHAIN);
    put_u32(&mut bytes, 68, END_OF_CHAIN);
    for slot in 0..109 {
        put_u32(&mut bytes, 76 + slot * 4, FREE);
    }
    bytes
}

fn self_referential_difat() -> Vec<u8> {
    let mut bytes = header();
    put_u32(&mut bytes, 68, 0);
    put_u32(&mut bytes, 508, 0);
    bytes
}

fn short_final_directory_chunk() -> Vec<u8> {
    let mut bytes = header();
    put_u32(&mut bytes, 44, 1);
    put_u32(&mut bytes, 48, 1);
    put_u32(&mut bytes, 76, 0);
    let mut fat = vec![0xFF; SECTOR];
    put_u32(&mut fat, 0, FAT_SECTOR_MARK);
    put_u32(&mut fat, 4, END_OF_CHAIN);
    bytes.extend(fat);
    bytes.extend([0; 100]);
    bytes
}

fn calamine_survives(bytes: Vec<u8>) {
    let outcome = catch_unwind(AssertUnwindSafe(|| Xls::new(Cursor::new(bytes)).is_err()));
    assert_eq!(outcome.ok(), Some(true));
}

#[test]
fn a_512_byte_self_referential_difat_is_an_error_in_calamine() {
    assert_eq!(self_referential_difat().len(), SECTOR);
    calamine_survives(self_referential_difat());
}

#[test]
fn a_short_final_directory_chunk_is_an_error_in_calamine() {
    calamine_survives(short_final_directory_chunk());
}

#[test]
fn iqleb_refuses_the_crafted_compound_files_before_calamine_allocates() {
    let dir = tempfile::tempdir().unwrap();
    for (label, bytes) in [
        ("difat", self_referential_difat()),
        ("directory", short_final_directory_chunk()),
    ] {
        for extension in ["xls", "xlsb", "xlsx"] {
            let error = refuse(
                dir.path(),
                &format!("{label}.{extension}"),
                &bytes,
                OutputFormat::Csv,
            );
            assert!(
                matches!(error, iqleb_core::IqlebError::InvalidData { .. }),
                "{label}.{extension}: {error}"
            );
        }
    }
}
