pub(crate) const MAX_EXCEL_XLSX_STREAMING_UNCOMPRESSED_BYTES: u64 = 32 * 1024 * 1024 * 1024;

pub(crate) const MAX_DECOMPRESSION_RATIO: u64 = 500;

pub(crate) const MIN_DECOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;

pub(crate) const PROBE_DECODED_BYTES: u64 = 4 * 1024 * 1024;

pub(crate) const PROBE_COMPRESSED_BYTES: u64 = 1024 * 1024;

pub(crate) const PROBE_READ_AHEAD_BYTES: u64 = 256 * 1024;

pub(crate) const PROBE_PROJECTION_DIVISOR: u64 = 4;

pub(crate) const ZSTD_MAX_WINDOW_LOG: u32 = 27;

pub(crate) const XZ_LZMA_MAX_MEMORY: u64 = 128 * 1024 * 1024;

pub(crate) const XZ_LZMA_MAX_DICTIONARY_BYTES: u64 = 96 * 1024 * 1024;

pub(crate) fn expansion_ceiling(compressed_len: u64) -> u64 {
    compressed_len
        .saturating_mul(MAX_DECOMPRESSION_RATIO)
        .max(MIN_DECOMPRESSED_BYTES)
}

pub(crate) const MAX_INFLATED_PARTS_RATIO: u64 = 100;

pub(crate) const MIN_INFLATED_PARTS_BYTES: u64 = 1024 * 1024 * 1024;

pub(crate) const MAX_RESOLVED_TEXT_RATIO: u64 = 500;

pub(crate) const MIN_RESOLVED_TEXT_BYTES: u64 = 1024 * 1024 * 1024;

pub(crate) fn inflated_parts_ceiling(file_len: u64) -> u64 {
    file_len
        .saturating_mul(MAX_INFLATED_PARTS_RATIO)
        .max(MIN_INFLATED_PARTS_BYTES)
}

pub(crate) fn resolved_text_ceiling(file_len: u64) -> u64 {
    file_len
        .saturating_mul(MAX_RESOLVED_TEXT_RATIO)
        .max(MIN_RESOLVED_TEXT_BYTES)
}
