#![cfg(target_os = "linux")]

use crate::common::options::options_for;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use iqleb_core::{convert, OutputFormat};

use crate::excel_legacy_allocation::{
    assert_refused_within_cap, set_u32, valid_workbook, write, Container, END_OF_CHAIN, SECTOR,
};

const NAMES: [&str; 3] = ["book.xls", "book.xlsb", "book.xlsx"];
const DAMAGED: &str = "expected XLS: its ";
const PATIENCE: Duration = Duration::from_secs(30);
const DIRECTORY_START: usize = 48;
const FIRST_DIFAT_SECTOR: usize = 68;
const DIFAT_SECTORS: usize = 72;
const DIFAT_ENTRIES: usize = 76;
const SECTOR_SHIFT: usize = 30;
const MINI_SECTOR_SHIFT: usize = 32;
const MINI_FAT_START: usize = 60;
const MINI_FAT_SECTORS: usize = 64;
const ROOT_ENTRY_START: usize = 116;
const ROOT_ENTRY_SIZE: usize = 120;
const STREAM_SECTOR: usize = 2;

fn assert_damaged_under_every_name(dir: &Path, bytes: &[u8], detail: &str) {
    for name in NAMES {
        let path = write(dir, name, bytes);
        assert_refused_within_cap(&path);
        let (sender, receiver) = mpsc::channel();
        let (input, output) = (path.clone(), dir.join("out.csv"));
        std::thread::spawn(move || {
            let result = convert(&input, &output, &options_for(OutputFormat::Csv), |_| {});
            sender.send(result.map_err(|error| error.to_string())).ok();
        });
        let message = receiver
            .recv_timeout(PATIENCE)
            .unwrap()
            .expect_err("a damaged container must be refused");
        assert!(
            message.contains(&format!("{DAMAGED}{detail}")),
            "{name}: {message}"
        );
    }
}

fn refused(file: &Container, detail: &str) {
    let dir = tempfile::tempdir().unwrap();
    assert_damaged_under_every_name(dir.path(), &file.bytes(), detail);
}

fn difat_sector(next: u32) -> Vec<u8> {
    let mut sector = vec![0xFFu8; SECTOR];
    sector[SECTOR - 4..].copy_from_slice(&next.to_le_bytes());
    sector
}

#[test]
fn a_header_with_no_sectors_after_it_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    assert_damaged_under_every_name(
        dir.path(),
        &valid_workbook().header,
        "FAT sectors cannot be read",
    );
}

#[test]
fn a_header_whose_difat_entries_all_name_sector_zero_is_refused() {
    let mut file = valid_workbook();
    set_u32(&mut file.header, FIRST_DIFAT_SECTOR, 0);
    for slot in 0..109 {
        set_u32(&mut file.header, DIFAT_ENTRIES + slot * 4, 0);
    }
    let dir = tempfile::tempdir().unwrap();
    assert_damaged_under_every_name(
        dir.path(),
        &file.header,
        "DIFAT chain runs past the end of the file",
    );
}

#[test]
fn a_file_cut_inside_a_sector_the_walk_needs_is_refused() {
    let whole = valid_workbook().bytes();
    let dir = tempfile::tempdir().unwrap();
    for cut in [
        SECTOR + 100,
        2 * SECTOR + 100,
        3 * SECTOR + 100,
        whole.len() - 100,
    ] {
        assert_damaged_under_every_name(dir.path(), &whole[..cut], "");
    }
}

#[test]
fn a_difat_chain_that_returns_to_an_earlier_sector_is_refused() {
    let mut file = valid_workbook();
    let first = (STREAM_SECTOR + file.stream.len() / SECTOR) as u32;
    set_u32(&mut file.header, FIRST_DIFAT_SECTOR, first);
    set_u32(&mut file.header, DIFAT_SECTORS, 2);
    let mut bytes = file.bytes();
    bytes.extend(difat_sector(first + 1));
    bytes.extend(difat_sector(first));
    let dir = tempfile::tempdir().unwrap();
    assert_damaged_under_every_name(dir.path(), &bytes, "DIFAT chain loops");
}

#[test]
fn a_difat_sector_past_the_end_of_the_file_is_refused() {
    let mut file = valid_workbook();
    set_u32(&mut file.header, FIRST_DIFAT_SECTOR, 5000);
    set_u32(&mut file.header, DIFAT_SECTORS, 1);
    refused(&file, "DIFAT chain runs past the end of the file");
}

#[test]
fn a_directory_chain_that_loops_through_an_empty_fat_sector_is_refused() {
    let mut file = valid_workbook();
    file.fat = vec![0; SECTOR / 4];
    refused(&file, "directory chain loops");
}

#[test]
fn a_directory_chain_through_a_cut_off_empty_fat_sector_is_refused() {
    let mut file = valid_workbook();
    file.fat = vec![0; SECTOR / 4];
    set_u32(&mut file.header, DIRECTORY_START, 9);
    let bytes = file.bytes();
    let dir = tempfile::tempdir().unwrap();
    assert_damaged_under_every_name(
        dir.path(),
        &bytes[..SECTOR + 44],
        "FAT sectors cannot be read",
    );
}

#[test]
fn a_directory_that_starts_at_the_end_of_chain_marker_is_refused() {
    let mut file = valid_workbook();
    set_u32(&mut file.header, DIRECTORY_START, END_OF_CHAIN);
    refused(&file, "directory is empty");
}

#[test]
fn a_workbook_chain_that_ends_before_the_declared_size_is_refused() {
    let mut file = valid_workbook();
    file.fat[STREAM_SECTOR] = END_OF_CHAIN;
    refused(&file, "workbook stream chain cannot be followed");
}

#[test]
fn a_fat_entry_past_the_end_of_the_file_is_refused() {
    for (index, value) in [
        (1, 5000),
        (1, 128),
        (STREAM_SECTOR, 5000),
        (STREAM_SECTOR, 128),
        (STREAM_SECTOR, 0x7FFF_FFFF),
    ] {
        let mut file = valid_workbook();
        file.fat[index] = value;
        refused(&file, "");
    }
}

#[test]
fn a_container_the_walk_can_follow_still_converts_under_every_workbook_name() {
    let dir = tempfile::tempdir().unwrap();
    for name in NAMES {
        let path = write(dir.path(), name, &valid_workbook().bytes());
        let options = options_for(OutputFormat::Csv);
        let output = dir.path().join(format!("{name}.csv"));
        assert_eq!(convert(&path, &output, &options, |_| {}).unwrap().rows, 1);
    }
}

#[test]
fn a_header_with_an_unsupported_sector_size_is_refused() {
    for (at, value, detail) in [
        (SECTOR_SHIFT, 10u16, "sector size is neither"),
        (SECTOR_SHIFT, 11, "sector size is neither"),
        (SECTOR_SHIFT, 13, "sector size is neither"),
        (SECTOR_SHIFT, 0, "sector size is neither"),
        (MINI_SECTOR_SHIFT, 7, "mini sector size is not"),
    ] {
        let mut file = valid_workbook();
        file.header[at..at + 2].copy_from_slice(&value.to_le_bytes());
        refused(&file, detail);
    }
}

#[test]
fn a_mini_stream_sector_cut_off_by_the_end_of_the_file_is_refused() {
    let bytes = with_mini_stream(|_, _, _| {});
    let dir = tempfile::tempdir().unwrap();
    assert_damaged_under_every_name(
        dir.path(),
        &bytes[..bytes.len() - 2 * SECTOR + 100],
        "mini stream chain cannot be followed",
    );
}

#[test]
fn a_container_without_a_workbook_stream_is_left_to_the_reader() {
    let mut file = valid_workbook();
    file.directory[128] = b'X';
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "other.xls", &file.bytes());
    let options = options_for(OutputFormat::Csv);
    let message = convert(&path, &dir.path().join("other.csv"), &options, |_| {})
        .unwrap_err()
        .to_string();
    assert!(!message.contains(DAMAGED), "{message}");
}

#[test]
fn a_file_that_ends_inside_its_header_is_refused() {
    let header = valid_workbook().header;
    let dir = tempfile::tempdir().unwrap();
    for cut in [8, 100, SECTOR - 1] {
        assert_damaged_under_every_name(dir.path(), &header[..cut], "header is cut short");
    }
}

#[test]
fn a_difat_that_lists_more_fat_sectors_than_the_file_holds_is_refused() {
    let mut file = valid_workbook();
    for slot in 0..109 {
        set_u32(&mut file.header, DIFAT_ENTRIES + slot * 4, 0);
    }
    refused(&file, "DIFAT lists more FAT sectors than the file holds");
}

fn with_mini_stream(configure: impl FnOnce(&mut Container, u32, u32)) -> Vec<u8> {
    let mut file = valid_workbook();
    let mini_fat = (STREAM_SECTOR + file.stream.len() / SECTOR) as u32;
    let mini_stream = mini_fat + 1;
    file.fat[mini_fat as usize] = END_OF_CHAIN;
    file.fat[mini_stream as usize] = END_OF_CHAIN;
    set_u32(&mut file.header, MINI_FAT_START, mini_fat);
    set_u32(&mut file.header, MINI_FAT_SECTORS, 1);
    set_u32(&mut file.directory, ROOT_ENTRY_START, mini_stream);
    set_u32(&mut file.directory, ROOT_ENTRY_SIZE, SECTOR as u32);
    configure(&mut file, mini_fat, mini_stream);
    let mut bytes = file.bytes();
    bytes.extend(vec![0xFFu8; SECTOR]);
    bytes.extend(vec![0u8; 2 * SECTOR]);
    bytes
}

#[test]
fn a_container_with_a_mini_stream_the_walk_can_follow_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "mini.xls", &with_mini_stream(|_, _, _| {}));
    let options = options_for(OutputFormat::Csv);
    let output = dir.path().join("mini.csv");
    assert_eq!(convert(&path, &output, &options, |_| {}).unwrap().rows, 1);
}

#[test]
fn a_mini_stream_or_mini_fat_chain_that_cannot_be_followed_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let broken: [fn(&mut Container, u32, u32); 5] = [
        |file, _, mini_stream| {
            file.fat[mini_stream as usize] = mini_stream + 1;
            file.fat[mini_stream as usize + 1] = END_OF_CHAIN;
        },
        |file, _, mini_stream| file.fat[mini_stream as usize] = mini_stream,
        |file, _, mini_stream| file.fat[mini_stream as usize] = 5000,
        |file, mini_fat, _| file.fat[mini_fat as usize] = mini_fat,
        |file, _, _| set_u32(&mut file.header, MINI_FAT_START, 5000),
    ];
    for configure in broken {
        assert_damaged_under_every_name(
            dir.path(),
            &with_mini_stream(configure),
            "mini stream chain cannot be followed",
        );
    }
}
