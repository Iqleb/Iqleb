#![cfg(target_os = "linux")]

use arrow::array::{ArrayRef, Int64Array, RecordBatch};
use arrow::ipc::root_as_footer;
use arrow::ipc::writer::FileWriter;
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::path::Path;
use std::sync::Arc;

const DAMAGED: &str = "the footer or schema of the Arrow IPC file is damaged";
const BATCHES: usize = 200;

struct Layout {
    entries: Vec<usize>,
    blocks: Vec<(i64, i32, i64)>,
    footer_start: usize,
}

fn valid_file() -> Vec<u8> {
    let batch = RecordBatch::try_from_iter(vec![(
        "v",
        Arc::new(Int64Array::from_iter_values(0..512)) as ArrayRef,
    )])
    .unwrap();
    let mut out = Vec::new();
    let mut writer = FileWriter::try_new(&mut out, &batch.schema()).unwrap();
    for _ in 0..BATCHES {
        writer.write(&batch).unwrap();
    }
    writer.finish().unwrap();
    drop(writer);
    out
}

fn layout(data: &[u8]) -> Layout {
    let tail = data.len() - 10;
    let length = i32::from_le_bytes(data[tail..tail + 4].try_into().unwrap()) as usize;
    let footer_start = tail - length;
    let footer = &data[footer_start..tail];
    let root = root_as_footer(footer).unwrap();
    let listed = root.recordBatches().unwrap();
    let entries = listed
        .iter()
        .map(|block| footer_start + block as *const _ as usize - footer.as_ptr() as usize)
        .collect();
    let blocks = listed
        .iter()
        .map(|b| (b.offset(), b.metaDataLength(), b.bodyLength()))
        .collect();
    Layout {
        entries,
        blocks,
        footer_start,
    }
}

fn set(data: &mut [u8], entry: usize, (offset, meta, body): (i64, i32, i64)) {
    data[entry..entry + 8].copy_from_slice(&offset.to_le_bytes());
    data[entry + 8..entry + 12].copy_from_slice(&meta.to_le_bytes());
    data[entry + 16..entry + 24].copy_from_slice(&body.to_le_bytes());
}

fn bytes_read() -> u64 {
    std::fs::read_to_string("/proc/self/io")
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("rchar: "))
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

fn refused_reading(dir: &Path, data: &[u8]) -> (String, u64) {
    let input = dir.join("damaged.arrow");
    let output = dir.join("damaged.csv");
    std::fs::write(&input, data).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let before = bytes_read();
    let error = convert(&input, &output, &options, |_| {}).unwrap_err();
    (error.to_string(), bytes_read() - before)
}

fn assert_linear(data: &[u8]) {
    let dir = tempfile::tempdir().unwrap();
    let (error, read) = refused_reading(dir.path(), data);
    assert!(error.contains(DAMAGED), "{error}");
    let bound = 4 * data.len() as u64 + 256 * 1024;
    assert!(
        read <= bound,
        "read {read} bytes of a {} byte file",
        data.len()
    );
}

fn reaching(layout: &Layout, index: usize) -> (i64, i32, i64) {
    let (offset, _, body) = layout.blocks[index];
    (
        offset,
        (layout.footer_start as i64 - offset - body - 1) as i32,
        body,
    )
}

#[test]
fn blocks_sharing_one_offset_with_a_large_metadata_length_are_refused_in_linear_work() {
    let mut data = valid_file();
    let layout = layout(&data);
    for &entry in &layout.entries {
        set(&mut data, entry, reaching(&layout, 0));
    }
    assert_linear(&data);
}

#[test]
fn blocks_at_rising_offsets_with_large_metadata_lengths_are_refused_in_linear_work() {
    let mut data = valid_file();
    let layout = layout(&data);
    for (index, &entry) in layout.entries.iter().enumerate() {
        set(&mut data, entry, reaching(&layout, index));
    }
    assert_linear(&data);
}

#[test]
fn blocks_in_reverse_order_with_large_metadata_lengths_are_refused_in_linear_work() {
    let mut data = valid_file();
    let layout = layout(&data);
    for (index, &entry) in layout.entries.iter().enumerate() {
        set(
            &mut data,
            entry,
            reaching(&layout, layout.entries.len() - 1 - index),
        );
    }
    assert_linear(&data);
}

#[test]
fn a_body_reaching_into_the_next_block_is_refused_before_any_message_is_read() {
    let mut data = valid_file();
    let layout = layout(&data);
    let (offset, meta, _) = layout.blocks[1];
    let next = layout.blocks[2].0;
    set(
        &mut data,
        layout.entries[1],
        (offset, meta, next - offset - meta as i64 + 1),
    );
    let first = layout.blocks[0].0 as usize;
    data[first..first + layout.blocks[0].1 as usize].fill(0xff);
    let dir = tempfile::tempdir().unwrap();
    let (error, _) = refused_reading(dir.path(), &data);
    assert!(error.contains(DAMAGED), "{error}");
}

fn first_block_as(meta: Option<i32>, offset: Option<i64>, pad: usize) -> String {
    let data = valid_file();
    let layout = layout(&data);
    let mut padded = data[..layout.footer_start].to_vec();
    padded.resize(layout.footer_start + pad, 0);
    padded.extend_from_slice(&data[layout.footer_start..]);
    let (first_offset, first_meta, body) = layout.blocks[0];
    set(
        &mut padded,
        layout.entries[0] + pad,
        (
            offset.unwrap_or(first_offset),
            meta.unwrap_or(first_meta),
            body,
        ),
    );
    let dir = tempfile::tempdir().unwrap();
    refused_reading(dir.path(), &padded).0
}

#[test]
fn a_negative_offset_is_refused_as_negative_bounds() {
    let error = first_block_as(None, Some(-8), 0);
    assert!(error.contains("negative block bounds"), "{error}");
}

#[test]
fn a_metadata_length_under_eight_is_out_of_range_and_eight_is_read() {
    let error = first_block_as(Some(7), None, 0);
    assert!(error.contains("message length is out of range"), "{error}");
    let error = first_block_as(Some(8), None, 0);
    assert!(error.contains("metadata of a record batch"), "{error}");
}

#[test]
fn a_metadata_length_is_in_range_up_to_the_batch_limit() {
    let limit: i32 = 64 * 1024 * 1024;
    let pad = limit as usize + 8;
    let error = first_block_as(Some(limit), None, pad);
    assert!(!error.contains("message length is out of range"), "{error}");
    let error = first_block_as(Some(limit + 1), None, pad);
    assert!(error.contains("message length is out of range"), "{error}");
}
