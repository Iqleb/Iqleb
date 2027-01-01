use std::fs::File;
use std::io::Read;
use std::path::Path;

use super::super::transcodes;
use crate::cancel::ConversionCancellation;
use crate::format::{Compression, CsvOptions, InputFormat};

const CHUNK_BYTES: usize = 1 << 20;
const HEADER_AND_DIRECTIVE_LINES: u64 = 2;

pub(crate) fn surely_holds_more_rows(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
    limit: u64,
    cancellation: &ConversionCancellation,
) -> bool {
    let plain_text = matches!(
        format,
        InputFormat::Csv | InputFormat::Tsv | InputFormat::Psv | InputFormat::Txt
    );
    let shortest = 2 * limit;
    plain_text
        && std::fs::metadata(path).is_ok_and(|metadata| metadata.len() > shortest)
        && !Compression::from_path(path).is_compressed()
        && csv.has_default_record_boundaries()
        && csv.fixed_widths.is_none()
        && !transcodes(path, csv.input_encoding(path))
        && File::open(path).is_ok_and(|file| {
            unquoted_lines_pass(file, limit + HEADER_AND_DIRECTIVE_LINES, cancellation)
        })
}

pub(super) fn unquoted_lines_pass(
    mut text: impl Read,
    limit: u64,
    cancellation: &ConversionCancellation,
) -> bool {
    let mut chunk = vec![0; CHUNK_BYTES];
    let mut lines = 0;
    let mut has_content = false;
    while !cancellation.is_cancelled() {
        let read = match text.read(&mut chunk) {
            Ok(0) => return lines + u64::from(has_content) > limit,
            Ok(read) => read,
            Err(_) => return false,
        };
        for byte in &chunk[..read] {
            match byte {
                b'\n' => {
                    lines += u64::from(has_content);
                    has_content = false;
                    if lines > limit {
                        return true;
                    }
                }
                b'"' => return false,
                b'\r' => {}
                _ => has_content = true,
            }
        }
    }
    false
}
