use std::fmt;

use crate::InputFormat;

#[derive(Debug)]
pub(in crate::read) struct BinaryFormat {
    kind: &'static str,
    rename: &'static str,
    pub(in crate::read) columnar: Option<InputFormat>,
}

impl fmt::Display for BinaryFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "it starts like {}; rename it to {}",
            self.kind, self.rename
        )
    }
}

impl std::error::Error for BinaryFormat {}

fn parquet_trailer((tail, len): (Vec<u8>, u64)) -> bool {
    let Some(trailer) = tail.len().checked_sub(8).map(|at| &tail[at..]) else {
        return false;
    };
    trailer.ends_with(b"PAR1")
        && u64::from(u32::from_le_bytes([
            trailer[0], trailer[1], trailer[2], trailer[3],
        ])) + 8
            <= len
}

fn orc_postscript((tail, _): (Vec<u8>, u64)) -> bool {
    let Some((&length, body)) = tail.split_last() else {
        return false;
    };
    body.len()
        .checked_sub(usize::from(length))
        .is_some_and(|at| body.get(at) == Some(&0x08) && body.ends_with(b"ORC"))
}

fn arrow_trailer((tail, _): (Vec<u8>, u64)) -> bool {
    tail.ends_with(b"ARROW1")
}

pub(in crate::read) fn detect_binary_format(
    head: &[u8],
    tail: impl Fn() -> (Vec<u8>, u64),
) -> Option<BinaryFormat> {
    let binary_follows = |len: usize| {
        head[len..]
            .iter()
            .take(64)
            .any(|b| b.is_ascii_control() && !b.is_ascii_whitespace())
    };
    let (kind, rename, columnar) =
        if head.starts_with(b"PAR1") && binary_follows(4) && parquet_trailer(tail()) {
            ("a Parquet file", ".parquet", Some(InputFormat::Parquet))
        } else if head.starts_with(b"ORC") && binary_follows(3) && orc_postscript(tail()) {
            ("an ORC file", ".orc", Some(InputFormat::Orc))
        } else if head.starts_with(b"Obj\x01") {
            ("an Avro file", ".avro", Some(InputFormat::Avro))
        } else if head.starts_with(b"ARROW1\0\0") && arrow_trailer(tail()) {
            ("an Arrow IPC file", ".arrow", Some(InputFormat::Arrow))
        } else if head.starts_with(b"<stata_dta>") {
            ("a Stata data file", ".dta", None)
        } else if head.starts_with(b"HEADER RECORD*******LIBRARY HEADER RECORD!!!!!!!") {
            ("a SAS transport file", ".xpt", None)
        } else if head.starts_with(b"SQLite format 3\0") {
            ("a SQLite database", ".db", None)
        } else if head.starts_with(b"PK\x03\x04") {
            (
                "a ZIP package such as an Excel or Word file",
                ".xlsx, .ods or .docx",
                None,
            )
        } else {
            return None;
        };
    Some(BinaryFormat {
        kind,
        rename,
        columnar,
    })
}
