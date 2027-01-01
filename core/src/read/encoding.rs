mod binary;
mod compression;
mod read_errors;
mod single_byte;
mod unicode;
mod utf8;

pub(super) use binary::detect_binary_format;
pub(super) use compression::{compression_mismatch, detect_unannounced_compression};
pub(crate) use read_errors::{csv_read_error, serde_json_error, text_io_error};
pub(super) use single_byte::{detect_single_byte_text, EncodingConflict};
pub(super) use unicode::{
    detect_byte_order_mark, detect_json_utf16_by_first_unit, detect_undeclared_utf16,
    detect_undeclared_utf32, ByteOrderMark,
};
pub(crate) use utf8::invalid_utf8;
pub(super) use utf8::{invalid_utf8_at, invalid_utf8_in};
