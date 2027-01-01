use super::*;

mod bytes;
mod inline_image;
mod scan;
mod values;

pub(super) use self::scan::marked_properties_refusal;

pub(super) use self::bytes::{
    find_line_marker, find_subslice, find_subslice_checked, is_pdf_delimiter, parse_u16, parse_u32,
    trim_pdf_line_end, trim_pdf_whitespace,
};

#[cfg(test)]
thread_local! {
    pub(super) static SCAN_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn is_pdf_whitespace(byte: u8) -> bool {
    matches!(byte, b'\0' | b'\t' | b'\n' | 0x0C | b'\r' | b' ')
}

pub(super) struct Lexer<'a> {
    pub(super) bytes: &'a [u8],
    pub(super) position: usize,
}
