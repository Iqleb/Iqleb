use parquet::basic::{Compression, Encoding as ParquetEncoding, GzipLevel, ZstdLevel};
use parquet::file::properties::{EnabledStatistics, WriterProperties, WriterVersion};

use super::{
    DEFAULT_ENCODER_COLUMNS, DICTIONARY_COLUMN_WORK_BYTES, MAX_ROW_GROUPS, PLAIN_COLUMN_WORK_BYTES,
};
use crate::convert::admission::MIB;
use crate::convert::MAX_PARQUET_ENCODE_JOBS;
use crate::format::Codec;

pub(super) fn compression(codec: Codec) -> Compression {
    match codec {
        Codec::Snappy => Compression::SNAPPY,
        Codec::Zstd { level } => Compression::ZSTD(ZstdLevel::try_new(level).unwrap_or_default()),
        Codec::Gzip => Compression::GZIP(GzipLevel::try_new(9).unwrap_or_default()),
        Codec::Lz4 => Compression::LZ4_RAW,
        Codec::None => Compression::UNCOMPRESSED,
    }
}

pub(super) fn writer_properties(
    codec: Codec,
    row_group_size: usize,
    columns: usize,
    dictionary: bool,
) -> WriterProperties {
    let mut builder = WriterProperties::builder()
        .set_compression(compression(codec))
        .set_dictionary_enabled(dictionary)
        .set_writer_version(WriterVersion::PARQUET_2_0)
        .set_statistics_enabled(EnabledStatistics::Page)
        .set_column_index_truncate_length(Some(64))
        .set_statistics_truncate_length(Some(64))
        .set_max_row_group_row_count(Some(row_group_size));
    if columns > DEFAULT_ENCODER_COLUMNS {
        builder = builder.set_encoding(ParquetEncoding::PLAIN);
    }
    builder.build()
}

pub(super) fn group_rows(base: usize, total_rows: Option<u64>, sent: usize) -> usize {
    let remaining = MAX_ROW_GROUPS.saturating_sub(sent);
    let doublings = (usize::BITS - remaining.leading_zeros()).saturating_sub(1);
    let doublings = 14u32.saturating_sub(doublings);
    let known = total_rows.map_or(0, |rows| rows.div_ceil(MAX_ROW_GROUPS as u64) as usize);
    base.max(known).saturating_mul(1 << doublings)
}

pub(super) fn column_workspace_bytes(columns: usize, dictionary: bool) -> usize {
    columns.saturating_mul(if columns <= DEFAULT_ENCODER_COLUMNS {
        2 * MIB
    } else if dictionary {
        DICTIONARY_COLUMN_WORK_BYTES
    } else {
        PLAIN_COLUMN_WORK_BYTES
    })
}

pub(super) fn encode_jobs(requested: Option<usize>) -> usize {
    let configured = || {
        let raw = std::env::var("IQLEB_PARQUET_JOBS").ok()?;
        raw.trim().parse::<usize>().ok()
    };
    let requested = requested.or_else(configured).map_or_else(
        || {
            std::thread::available_parallelism()
                .map_or(1, |n| crate::convert::text_parquet_jobs(n.get()).1)
        },
        |jobs| jobs.clamp(1, MAX_PARQUET_ENCODE_JOBS),
    );
    crate::convert::resources::current().map_or(requested, |allocation| {
        requested.min(allocation.parquet_jobs)
    })
}
