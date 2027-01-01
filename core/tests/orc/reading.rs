use super::support::*;
use crate::common;
use crate::common::parquet_footer::parquet_bytes;
use crate::orc_support_files::{copy_to, fixture_path};
use arrow::array::{Int64Array, RecordBatch, StringArray, TimestampNanosecondArray};
use arrow::datatypes::{DataType, Field, Schema, TimeUnit};
use common::{convert_to, inspect, schema_of};
use iqleb_core::OutputFormat;
use orc_rust::ArrowWriterBuilder;
use prost::Message;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

fn deflate_orc_block(bytes: &[u8]) -> Vec<u8> {
    let mut encoder =
        flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(bytes).expect("compress ORC block");
    let compressed = encoder.finish().expect("finish ORC block");
    let block_length = (compressed.len() as u32) << 1;
    let mut block = Vec::with_capacity(compressed.len() + 3);
    block.extend_from_slice(&block_length.to_le_bytes()[..3]);
    block.extend_from_slice(&compressed);
    block
}

fn write_compressed_orc(input: &Path, output: &Path) {
    let bytes = std::fs::read(input).expect("read ORC fixture");
    let (mut postscript, postscript_start) = read_postscript(&bytes);
    let footer_length = postscript.footer_length.unwrap() as usize;
    let metadata_length = postscript.metadata_length.unwrap() as usize;
    let footer_start = postscript_start - footer_length;
    let metadata_start = footer_start - metadata_length;
    let mut footer = orc_rust::proto::Footer::decode(&bytes[footer_start..postscript_start])
        .expect("decode ORC footer");
    let metadata = &bytes[metadata_start..footer_start];
    let prefix_length = footer
        .stripes
        .first()
        .and_then(|stripe| stripe.offset)
        .unwrap_or_default() as usize;
    let prefix = &bytes[..prefix_length];

    let mut stripes = Vec::new();
    for stripe in &mut footer.stripes {
        let offset = stripe.offset.unwrap_or_default() as usize;
        let index_length = stripe.index_length.unwrap_or_default() as usize;
        let data_length = stripe.data_length.unwrap_or_default() as usize;
        let footer_length = stripe.footer_length.unwrap_or_default() as usize;
        let stripe_footer_start = offset + index_length + data_length;
        let stripe_footer_end = stripe_footer_start + footer_length;
        let mut stripe_footer =
            orc_rust::proto::StripeFooter::decode(&bytes[stripe_footer_start..stripe_footer_end])
                .expect("decode stripe footer");
        let mut raw_offset = offset;
        let mut index_bytes = 0usize;
        let mut data_bytes = 0usize;
        let mut compressed_streams = Vec::new();
        for stream in &mut stripe_footer.streams {
            let length = stream.length.unwrap_or_default() as usize;
            let end = raw_offset + length;
            let compressed = deflate_orc_block(&bytes[raw_offset..end]);
            stream.length = Some(compressed.len() as u64);
            if raw_offset - offset < index_length {
                index_bytes += compressed.len();
            } else {
                data_bytes += compressed.len();
            }
            compressed_streams.push(compressed);
            raw_offset = end;
        }
        let compressed_footer = deflate_orc_block(&stripe_footer.encode_to_vec());
        let mut packed = compressed_streams.into_iter().flatten().collect::<Vec<_>>();
        packed.extend_from_slice(&compressed_footer);
        stripe.offset =
            Some((prefix_length + stripes.iter().map(|s: &Vec<u8>| s.len()).sum::<usize>()) as u64);
        stripe.index_length = Some(index_bytes as u64);
        stripe.data_length = Some(data_bytes as u64);
        stripe.footer_length = Some(compressed_footer.len() as u64);
        stripes.push(packed);
    }

    footer.content_length = Some(stripes.iter().map(Vec::len).sum::<usize>() as u64);
    let compressed_metadata = deflate_orc_block(metadata);
    let compressed_footer = deflate_orc_block(&footer.encode_to_vec());
    postscript.footer_length = Some(compressed_footer.len() as u64);
    postscript.metadata_length = Some(compressed_metadata.len() as u64);
    postscript.compression = Some(orc_rust::proto::CompressionKind::Zlib.into());
    postscript.compression_block_size = Some(256 * 1024);

    let mut packed = prefix.to_vec();
    packed.extend(stripes.into_iter().flatten());
    packed.extend_from_slice(&compressed_metadata);
    packed.extend_from_slice(&compressed_footer);
    write_with_postscript(output, packed, &postscript);
}

#[test]
fn orc_round_trips_and_offers_every_tabular_output() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("events.orc");
    write_orc(&path);

    let info = inspect(&path);
    assert_eq!(
        schema_of(&info),
        vec![
            ("id".into(), "integer".into()),
            ("name".into(), "string".into()),
            ("active".into(), "boolean".into()),
        ]
    );
    assert_eq!(info.row_count, Some(2));
    assert_eq!(info.sample[0][0].as_deref(), Some("7"));
    assert_eq!(info.sample[0][1].as_deref(), Some("orc"));

    for output in &OutputFormat::ALL[..7] {
        let converted = convert_to(&path, *output);
        let output_info = iqleb_core::inspect(&converted, None)
            .unwrap_or_else(|error| panic!("{output:?} output should re-read: {error}"));
        assert_eq!(output_info.row_count, Some(2), "{output:?}");
        assert_eq!(output_info.columns.len(), 3, "{output:?}");
    }
}

#[test]
fn compressed_orc_round_trips_through_the_guarded_reader() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("plain.orc");
    let compressed = dir.path().join("compressed.orc");
    write_orc(&plain);
    write_compressed_orc(&plain, &compressed);

    let info = inspect(&compressed);
    assert_eq!(info.row_count, Some(2));
    assert_eq!(info.sample[0][0].as_deref(), Some("7"));
    assert_eq!(info.sample[0][1].as_deref(), Some("orc"));
}

fn write_orc_without_metadata(input: &Path, output: &Path) {
    let bytes = std::fs::read(input).expect("read ORC fixture");
    let (mut postscript, postscript_start) = read_postscript(&bytes);
    let footer_length = postscript.footer_length.unwrap() as usize;
    let metadata_length = postscript.metadata_length.unwrap() as usize;
    let footer_start = postscript_start - footer_length;
    let metadata_start = footer_start - metadata_length;
    postscript.metadata_length = None;

    let mut packed = bytes[..metadata_start].to_vec();
    packed.extend_from_slice(&bytes[footer_start..postscript_start]);
    write_with_postscript(output, packed, &postscript);
}

#[test]
fn orc_without_a_metadata_section_opens_and_converts() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("plain.orc");
    let bare = dir.path().join("bare.orc");
    write_orc(&plain);
    write_orc_without_metadata(&plain, &bare);

    let info = inspect(&bare);
    assert_eq!(info.row_count, Some(2));
    assert_eq!(info.sample[0][0].as_deref(), Some("7"));
    assert_eq!(info.sample[0][1].as_deref(), Some("orc"));

    let converted = convert_to(&bare, OutputFormat::Csv);
    let output_info = iqleb_core::inspect(&converted, None).expect("CSV output should re-read");
    assert_eq!(output_info.row_count, Some(2));
    assert_eq!(output_info.columns.len(), 3);
}

#[test]
fn a_pre_1970_orc_timestamp_keeps_its_fractional_second() {
    let dir = tempfile::tempdir().unwrap();
    let orc = orc_timestamp_fixture(dir.path(), "pre1970_fraction.orc");
    let (csv, _) = csv_with_notes(&orc);
    assert_eq!(csv, "t\n1969-07-20T20:17:40.500\n1969-12-31T23:59:59.500\n");
}

#[test]
fn orc_nanosecond_timestamps_convert_like_the_same_parquet_values() {
    let dir = tempfile::tempdir().unwrap();
    let orc = orc_timestamp_fixture(dir.path(), "nanoseconds.orc");
    let parquet = dir.path().join("parquet_nanoseconds.parquet");
    let schema = Arc::new(Schema::new(vec![Field::new(
        "t",
        DataType::Timestamp(TimeUnit::Nanosecond, None),
        true,
    )]));
    let values =
        TimestampNanosecondArray::from(vec![1_704_067_200_123_456_789, -14_182_939_876_543_211]);
    let batch = RecordBatch::try_new(schema, vec![Arc::new(values) as _]).unwrap();
    std::fs::write(&parquet, parquet_bytes(&batch, None)).unwrap();

    let (from_orc, _) = csv_with_notes(&orc);
    let (from_parquet, _) = csv_with_notes(&parquet);
    assert_eq!(from_orc, from_parquet);
    assert_eq!(
        from_orc,
        "t\n2024-01-01T00:00:00.123456\n1969-07-20T20:17:40.123457\n"
    );
}

fn write_wide_text_orc(path: &Path, rows: usize, width: usize) {
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("body", DataType::Utf8, false),
    ]));
    let file = File::create(path).expect("create wide ORC fixture");
    let mut writer = ArrowWriterBuilder::new(file, schema.clone())
        .with_batch_size(500)
        .try_build()
        .expect("create ORC writer");
    let text = "x".repeat(width);
    for start in (0..rows).step_by(500) {
        let end = (start + 500).min(rows);
        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(Int64Array::from_iter_values(start as i64..end as i64)) as _,
                Arc::new(StringArray::from(vec![text.as_str(); end - start])) as _,
            ],
        )
        .expect("valid wide ORC batch");
        writer.write(&batch).expect("write wide ORC batch");
    }
    writer.close().expect("close wide ORC fixture");
}

fn add_text_statistics(path: &Path, column: usize, rows: u64, bytes: i64) {
    let data = std::fs::read(path).expect("read ORC fixture");
    let (mut postscript, postscript_start) = read_postscript(&data);
    let footer_start = postscript_start - postscript.footer_length.unwrap() as usize;
    let mut footer = orc_rust::proto::Footer::decode(&data[footer_start..postscript_start])
        .expect("decode ORC footer");
    footer
        .statistics
        .resize_with(footer.types.len(), Default::default);
    footer.statistics[column] = orc_rust::proto::ColumnStatistics {
        number_of_values: Some(rows),
        string_statistics: Some(orc_rust::proto::StringStatistics {
            sum: Some(bytes),
            ..Default::default()
        }),
        ..Default::default()
    };
    let footer_bytes = footer.encode_to_vec();
    postscript.footer_length = Some(footer_bytes.len() as u64);
    let mut packed = data[..footer_start].to_vec();
    packed.extend_from_slice(&footer_bytes);
    write_with_postscript(path, packed, &postscript);
}

fn assert_wide_text_orc_converts(rows: usize, width: usize) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("docs.orc");
    write_wide_text_orc(&input, rows, width);
    add_text_statistics(&input, 2, rows as u64, (rows * width) as i64);
    let output = convert_to(&input, OutputFormat::Csv);
    let text = std::fs::read_to_string(output).unwrap();
    assert_eq!(text.lines().count(), rows + 1);
}

#[test]
fn wide_text_orc_over_the_batch_limit_converts_in_smaller_batches() {
    assert_wide_text_orc_converts(9_000, 10_240);
}

#[test]
fn inspect_orders_orc_decimals_numerically() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = copy_to(dir.path(), &fixture_path("orc-decimals", "prices.orc"));
    let info = inspect(&path);
    let column = &info.columns[1];
    assert_eq!(column.name, "price");
    assert_eq!(column.stats.min.as_deref(), Some("5.00"));
    assert_eq!(column.stats.max.as_deref(), Some("1234.50"));
}
