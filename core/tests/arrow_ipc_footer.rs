use crate::arrow_ipc::support::footer_range;
use arrow::array::{ArrayRef, DictionaryArray, Float64Array, Int32Array, RecordBatch, StringArray};
use arrow::datatypes::Int32Type;
use arrow::ipc::writer::{FileWriter, IpcWriteOptions};
use arrow::ipc::{root_as_footer, MetadataVersion};
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};
use std::path::Path;
use std::sync::Arc;

const DAMAGED: &str = "the footer or schema of the Arrow IPC file is damaged";
const DAMAGED_MESSAGE: &str = "the metadata of a record batch in the Arrow IPC file is damaged";

fn floats(rows: usize) -> RecordBatch {
    RecordBatch::try_from_iter(vec![(
        "f",
        Arc::new(Float64Array::from_iter_values(
            (0..rows).map(|i| i as f64 / 3.0),
        )) as ArrayRef,
    )])
    .unwrap()
}

fn dictionary(rows: i32) -> RecordBatch {
    let keys = Int32Array::from_iter_values((0..rows).map(|i| i % 3));
    let values = StringArray::from(vec!["red", "green", "blue"]);
    let column = DictionaryArray::<Int32Type>::try_new(keys, Arc::new(values)).unwrap();
    RecordBatch::try_from_iter(vec![("c", Arc::new(column) as ArrayRef)]).unwrap()
}

fn file_of(batches: &[RecordBatch], schema_from: &RecordBatch) -> Vec<u8> {
    let mut out = Vec::new();
    let mut writer = FileWriter::try_new(&mut out, &schema_from.schema()).unwrap();
    for batch in batches {
        writer.write(batch).unwrap();
    }
    writer.finish().unwrap();
    drop(writer);
    out
}

fn csv_of(dir: &Path, data: &[u8]) -> Result<String, String> {
    let input = dir.join("x.arrow");
    let output = dir.join("x.csv");
    std::fs::write(&input, data).unwrap();
    let _ = std::fs::remove_file(&output);
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(&input, &output, &options, |_| {}).map_err(|e| e.to_string())?;
    Ok(std::fs::read_to_string(&output).unwrap())
}

fn rows_of(dir: &Path, data: &[u8]) -> Result<Option<u64>, String> {
    let input = dir.join("x.arrow");
    std::fs::write(&input, data).unwrap();
    inspect(&input, None)
        .map(|info| info.row_count)
        .map_err(|e| e.to_string())
}

pub(crate) fn sweep(name: &str, data: &[u8]) -> (usize, usize) {
    let dir = tempfile::tempdir().unwrap();
    let reference = csv_of(dir.path(), data).unwrap();
    let reference_rows = rows_of(dir.path(), data).unwrap();
    let (mut refused, mut identical) = (0, 0);
    for at in footer_range(data) {
        for change in [|_: u8| 0, |_: u8| 0xff, |b: u8| b ^ 0x55] {
            let mut damaged = data.to_vec();
            damaged[at] = change(damaged[at]);
            if damaged == data {
                continue;
            }
            match csv_of(dir.path(), &damaged) {
                Ok(text) => {
                    assert_eq!(text, reference, "{name}: footer byte {at} changed the data");
                    identical += 1;
                }
                Err(_) => refused += 1,
            }
            if let Ok(rows) = rows_of(dir.path(), &damaged) {
                assert_eq!(
                    rows, reference_rows,
                    "{name}: footer byte {at} changed inspect"
                );
            }
        }
    }
    (refused, identical)
}

#[test]
fn no_footer_byte_changes_the_data_of_a_floating_point_file() {
    let batch = floats(8);
    let (refused, identical) = sweep("float64", &file_of(std::slice::from_ref(&batch), &batch));
    assert!(refused > 0 && identical > 0, "{refused} {identical}");
}

#[test]
fn no_footer_byte_changes_the_data_of_a_dictionary_file_with_several_batches() {
    let batch = dictionary(7);
    let (refused, _) = sweep(
        "dictionary",
        &file_of(&[batch.clone(), dictionary(5), dictionary(2)], &batch),
    );
    assert!(refused > 0, "{refused}");
}

#[test]
fn a_footer_that_lists_no_batches_for_a_file_that_has_them_is_refused() {
    let batch = floats(8);
    let honest = file_of(std::slice::from_ref(&batch), &batch);
    let empty = file_of(&[], &batch);
    let footer = footer_range(&honest);
    let mut forged = honest[..footer.start].to_vec();
    let empty_footer = &empty[footer_range(&empty)];
    forged.extend_from_slice(empty_footer);
    forged.extend_from_slice(&(empty_footer.len() as i32).to_le_bytes());
    forged.extend_from_slice(b"ARROW1");
    let dir = tempfile::tempdir().unwrap();
    let message = csv_of(dir.path(), &forged).unwrap_err();
    assert!(message.ends_with(DAMAGED), "{message}");
    let message = rows_of(dir.path(), &forged).unwrap_err();
    assert!(message.ends_with(DAMAGED), "{message}");
}

#[test]
fn a_footer_schema_that_differs_from_the_schema_message_is_refused() {
    let batch = floats(8);
    let other = RecordBatch::try_from_iter(vec![(
        "f",
        Arc::new(arrow::array::Float32Array::from_iter_values(
            (0..8).map(|i| i as f32),
        )) as ArrayRef,
    )])
    .unwrap();
    let honest = file_of(std::slice::from_ref(&batch), &batch);
    let alien = file_of(std::slice::from_ref(&other), &other);
    let (a, b) = (footer_range(&honest), footer_range(&alien));
    let (footer, alien_footer) = (&honest[a.clone()], &alien[b]);
    assert_eq!(footer.len(), alien_footer.len());
    let mut forged = honest.clone();
    forged[a].copy_from_slice(alien_footer);
    let dir = tempfile::tempdir().unwrap();
    let message = csv_of(dir.path(), &forged).unwrap_err();
    assert!(message.ends_with(DAMAGED), "{message}");
}

#[test]
fn valid_files_with_zero_one_and_many_batches_still_convert() {
    let dir = tempfile::tempdir().unwrap();
    let batch = floats(8);
    for count in [0, 1, 50] {
        let batches = vec![batch.clone(); count];
        let text = csv_of(dir.path(), &file_of(&batches, &batch)).unwrap();
        assert_eq!(text.lines().count(), 1 + 8 * count);
    }
    let dictionary_batch = dictionary(7);
    let text = csv_of(
        dir.path(),
        &file_of(
            &[dictionary_batch.clone(), dictionary(5)],
            &dictionary_batch,
        ),
    )
    .unwrap();
    assert_eq!(text.lines().count(), 13);
}

const BLOCK: usize = 24;

type Edit = Box<dyn Fn(&mut Vec<u8>)>;

struct Footer {
    batches: usize,
    dictionaries: usize,
}

fn locate(data: &[u8]) -> (Footer, usize, usize) {
    let range = footer_range(data);
    let footer = root_as_footer(&data[range.clone()]).unwrap();
    let base = data.as_ptr() as usize;
    let batches = footer.recordBatches().unwrap();
    let dictionaries = footer.dictionaries().unwrap();
    (
        Footer {
            batches: batches.bytes().as_ptr() as usize - base,
            dictionaries: dictionaries.bytes().as_ptr() as usize - base,
        },
        batches.len(),
        dictionaries.len(),
    )
}

fn block(data: &[u8], at: usize) -> [u8; BLOCK] {
    data[at..at + BLOCK].try_into().unwrap()
}

fn get_i64(data: &[u8], at: usize) -> i64 {
    i64::from_le_bytes(data[at..at + 8].try_into().unwrap())
}

fn add_i64(data: &mut [u8], at: usize, delta: i64) {
    let value = i64::from_le_bytes(data[at..at + 8].try_into().unwrap()) + delta;
    data[at..at + 8].copy_from_slice(&value.to_le_bytes());
}

fn dictionary_file() -> Vec<u8> {
    let batch = dictionary(7);
    file_of(&[batch.clone(), dictionary(5), dictionary(2)], &batch)
}

fn assert_refused(name: &str, data: &[u8]) {
    let dir = tempfile::tempdir().unwrap();
    let refusals = [
        csv_of(dir.path(), data).unwrap_err(),
        rows_of(dir.path(), data).unwrap_err(),
    ];
    for message in refusals {
        assert!(
            message.ends_with(DAMAGED) || message.ends_with(DAMAGED_MESSAGE),
            "{name}: {message}"
        );
    }
}

#[test]
fn footers_that_misplace_or_misdescribe_blocks_are_refused() {
    refuse_forged_footers(dictionary_file());
}

#[test]
fn footers_that_misplace_blocks_are_refused_when_the_first_message_has_no_prefix() {
    refuse_forged_footers(bare_first_message(&dictionary_file()));
}

fn refuse_forged_footers(data: Vec<u8>) {
    let (at, batches, dictionaries) = locate(&data);
    assert!(batches >= 3 && dictionaries >= 1);
    let first = at.batches;
    let last = at.batches + (batches - 1) * BLOCK;
    let cases: Vec<(&str, Edit)> = vec![
        (
            "dictionary listed as a batch",
            Box::new(move |d| {
                let (batch, dictionary) = (block(d, first), block(d, at.dictionaries));
                d[first..first + BLOCK].copy_from_slice(&dictionary);
                d[at.dictionaries..at.dictionaries + BLOCK].copy_from_slice(&batch);
            }),
        ),
        (
            "dictionaries dropped",
            Box::new(move |d| {
                d[at.dictionaries - 4..at.dictionaries].copy_from_slice(&0u32.to_le_bytes())
            }),
        ),
        (
            "last batch dropped",
            Box::new(move |d| {
                d[at.batches - 4..at.batches].copy_from_slice(&(batches as u32 - 1).to_le_bytes())
            }),
        ),
        (
            "first batch dropped",
            Box::new(move |d| {
                let rest = d[first + BLOCK..last + BLOCK].to_vec();
                d[first..last].copy_from_slice(&rest);
                d[at.batches - 4..at.batches].copy_from_slice(&(batches as u32 - 1).to_le_bytes());
            }),
        ),
        (
            "batch repeated",
            Box::new(move |d| {
                let again = block(d, first);
                d[last..last + BLOCK].copy_from_slice(&again);
            }),
        ),
        (
            "batches swapped",
            Box::new(move |d| {
                let (a, b) = (block(d, first), block(d, last));
                d[first..first + BLOCK].copy_from_slice(&b);
                d[last..last + BLOCK].copy_from_slice(&a);
            }),
        ),
        (
            "body length longer",
            Box::new(move |d| add_i64(d, first + 16, 8)),
        ),
        (
            "metadata length shorter",
            Box::new(move |d| {
                let meta = i32::from_le_bytes(d[first + 8..first + 12].try_into().unwrap());
                d[first + 8..first + 12].copy_from_slice(&(meta - 8).to_le_bytes());
                add_i64(d, first + 16, 8);
            }),
        ),
        ("offset moved", Box::new(move |d| add_i64(d, last, 8))),
    ];
    for (name, edit) in cases {
        let mut damaged = data.clone();
        edit(&mut damaged);
        assert_refused(name, &damaged);
    }
}

#[test]
fn files_with_a_padded_header_and_no_dictionaries_still_convert() {
    let dir = tempfile::tempdir().unwrap();
    let batch = floats(8);
    for (alignment, legacy, version) in [
        (8, false, MetadataVersion::V5),
        (16, false, MetadataVersion::V5),
        (64, false, MetadataVersion::V5),
        (8, true, MetadataVersion::V4),
    ] {
        let options = IpcWriteOptions::try_new(alignment, legacy, version).unwrap();
        let mut out = Vec::new();
        let mut writer =
            FileWriter::try_new_with_options(&mut out, &batch.schema(), options).unwrap();
        writer.write(&batch).unwrap();
        writer.finish().unwrap();
        drop(writer);
        assert_eq!(
            csv_of(dir.path(), &out).unwrap().lines().count(),
            9,
            "{alignment}"
        );
    }
}

#[test]
fn a_damaged_or_displaced_end_of_stream_marker_is_refused() {
    let data = dictionary_file();
    let range = footer_range(&data);
    let marker = range.start - 8;
    assert_eq!(
        data[marker..range.start],
        [0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0]
    );
    for (name, at, value) in [("continuation", marker, 0x01), ("length", marker + 4, 0x01)] {
        let mut damaged = data.clone();
        damaged[at] = value;
        assert_refused(name, &damaged);
    }
    let mut gap = data[..range.start].to_vec();
    gap.extend_from_slice(&[0; 8]);
    gap.extend_from_slice(&data[range.start..]);
    assert_refused("gap before the footer", &gap);
    let mut legacy = data.clone();
    legacy.drain(marker..marker + 4);
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        csv_of(dir.path(), &legacy).unwrap(),
        csv_of(dir.path(), &data).unwrap()
    );
}

#[test]
fn a_batch_listed_twice_in_the_footer_is_refused() {
    let batch = floats(8);
    let data = file_of(&[batch.clone(), batch.clone(), batch.clone()], &batch);
    let range = footer_range(&data);
    let (at, batches, _) = locate(&data);
    assert_eq!(batches, 3);
    let third = get_i64(&data, at.batches + 2 * BLOCK) as usize;
    let mut footer = data[range.clone()].to_vec();
    let second = at.batches + BLOCK - range.start;
    let copy = footer[second..second + BLOCK].to_vec();
    footer[second + BLOCK..second + 2 * BLOCK].copy_from_slice(&copy);
    let mut forged = data[..third].to_vec();
    forged.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0]);
    forged.extend_from_slice(&footer);
    forged.extend_from_slice(&(footer.len() as i32).to_le_bytes());
    forged.extend_from_slice(b"ARROW1");
    assert_refused("batch listed twice", &forged);
}

fn first_message(data: &[u8]) -> (usize, usize) {
    let start = data[6..].iter().position(|&b| b != 0).unwrap() + 6;
    let length = u32::from_le_bytes(data[start + 4..start + 8].try_into().unwrap()) as usize;
    (start, length)
}

fn bare_first_message(data: &[u8]) -> Vec<u8> {
    let (start, length) = first_message(data);
    let mut out = data[..start].to_vec();
    out.extend_from_slice(&data[start + 8..start + 8 + length]);
    out.extend_from_slice(&[0; 8]);
    out.extend_from_slice(&data[start + 8 + length..]);
    out
}

#[test]
fn a_damaged_start_of_the_file_is_refused() {
    let data = dictionary_file();
    let mut magic = data.clone();
    magic[0] ^= 0x01;
    assert_refused("magic", &magic);
}

#[test]
fn an_unreadable_first_message_leaves_the_footer_in_charge() {
    let data = dictionary_file();
    let dir = tempfile::tempdir().unwrap();
    let reference = csv_of(dir.path(), &data).unwrap();
    let (start, _) = first_message(&data);
    for length in [0u32, 0x00ff_ffff, 0x7fff_ffff] {
        let mut damaged = data.clone();
        damaged[start + 4..start + 8].copy_from_slice(&length.to_le_bytes());
        assert_eq!(csv_of(dir.path(), &damaged).unwrap(), reference, "{length}");
    }
}

#[test]
fn a_first_message_without_the_encapsulation_prefix_still_converts() {
    let batch = floats(8);
    let data = bare_first_message(&file_of(std::slice::from_ref(&batch), &batch));
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(csv_of(dir.path(), &data).unwrap().lines().count(), 9);
    let (refused, identical) = sweep("bare first message", &data);
    assert!(refused > 0 && identical > 0, "{refused} {identical}");
    let dictionaries = bare_first_message(&dictionary_file());
    assert_eq!(
        csv_of(dir.path(), &dictionaries).unwrap().lines().count(),
        15
    );
}

#[test]
fn a_large_region_before_the_footer_is_judged_in_bounded_time() {
    let batch = floats(8);
    let empty = file_of(&[], &batch);
    let footer = &empty[footer_range(&empty)];
    let dir = tempfile::tempdir().unwrap();
    for filler in [
        vec![0xffu8; 8 << 20],
        [0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0].repeat(1 << 20),
    ] {
        let mut data = b"ARROW1\0\0".to_vec();
        data.extend_from_slice(&filler);
        data.extend_from_slice(footer);
        data.extend_from_slice(&(footer.len() as i32).to_le_bytes());
        data.extend_from_slice(b"ARROW1");
        let started = std::time::Instant::now();
        let _ = csv_of(dir.path(), &data);
        let _ = rows_of(dir.path(), &data);
        assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
    }
}
