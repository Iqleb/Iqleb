use std::io::{BufRead, Read};
use std::path::Path;

use crate::detail::Detail;
use crate::format::{Compression, CsvOptions, InputFormat, OutputFormat};
use crate::read::{open_text, TextSource};
use crate::IqlebError;

pub(crate) const CANDIDATES: [u8; 4] = *b",\t;|";

const SNIFF_LINES: usize = 10;

const SNIFF_MAX_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TxtSniff {
    Empty,
    Delimited(u8),
    NotDelimited,
}

pub(crate) struct SepDirective {
    pub delimiter: u8,
    pub len: u64,
}

pub(crate) fn sep_directive(
    path: &Path,
    csv: &CsvOptions,
) -> Result<Option<SepDirective>, IqlebError> {
    if csv.fixed_widths.is_some() {
        return Ok(None);
    }
    let crate::read::TextInput { reader, trip } =
        open_text(path, TextSource::Delimited(csv.input_encoding(path)))?;
    let mut head = Vec::with_capacity(7);
    reader
        .take(7)
        .read_to_end(&mut head)
        .map_err(|e| trip.promote(IqlebError::io(path, e)))?;
    Ok(parse_sep_directive(&head))
}

pub(crate) fn parse_sep_directive(head: &[u8]) -> Option<SepDirective> {
    let rest = head.strip_prefix(b"sep=")?;
    let (&delimiter, rest) = rest.split_first()?;
    if !delimiter.is_ascii() || matches!(delimiter, b'\r' | b'\n' | b'"') {
        return None;
    }
    let newline = match rest {
        [b'\r', b'\n', ..] => 2,
        [b'\n' | b'\r', ..] => 1,
        _ => return None,
    };
    Some(SepDirective {
        delimiter,
        len: 5 + newline,
    })
}

pub(crate) fn sniff_file(
    path: &Path,
    preferred: Option<u8>,
    csv: &CsvOptions,
) -> Result<TxtSniff, IqlebError> {
    if let Some(directive) = sep_directive(path, csv)? {
        return Ok(TxtSniff::Delimited(directive.delimiter));
    }
    let crate::read::TextInput { reader, trip } =
        open_text(path, TextSource::Delimited(csv.input_encoding(path)))?;
    sniff(reader.take(SNIFF_MAX_BYTES), preferred, csv)
        .map_err(|e| trip.promote(IqlebError::io(path, e)))
}

#[cfg(feature = "fuzzing")]
pub(crate) fn sniff_bytes(bytes: &[u8]) -> TxtSniff {
    sniff(bytes, None, &CsvOptions::default()).expect("in-memory sniff cannot fail")
}

fn read_record(reader: &mut impl BufRead, buf: &mut Vec<u8>) -> std::io::Result<usize> {
    let mut read = 0;
    loop {
        let chunk = reader.fill_buf()?;
        let (take, ended) = match memchr::memchr2(b'\n', b'\r', chunk) {
            Some(at) => (at + 1, true),
            None => (chunk.len(), false),
        };
        buf.extend_from_slice(&chunk[..take]);
        reader.consume(take);
        read += take;
        if ended || take == 0 {
            return Ok(read);
        }
    }
}

fn sniff(
    mut reader: impl BufRead,
    preferred: Option<u8>,
    csv: &CsvOptions,
) -> std::io::Result<TxtSniff> {
    let quote = csv.quote.unwrap_or(b'"');
    let mut counts = [0usize; CANDIDATES.len()];
    let mut in_every_line = [true; CANDIDATES.len()];
    let mut records = 0usize;
    let mut buf = Vec::new();
    while records < SNIFF_LINES {
        buf.clear();
        if read_record(&mut reader, &mut buf)? == 0 {
            break;
        }
        if csv.comment.is_some() && buf.first().copied() == csv.comment {
            continue;
        }
        if buf.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        records += 1;
        let mut row = [0usize; CANDIDATES.len()];
        let (mut quoted, mut escaped, mut closed, mut prev, mut from) =
            (false, false, false, b'\n', 0);
        loop {
            for &b in &buf[from..] {
                if quoted {
                    if escaped {
                        escaped = false;
                    } else if Some(b) == csv.escape && b != quote {
                        escaped = true;
                    } else if b == quote {
                        quoted = false;
                        closed = true;
                    }
                } else if b == quote && (closed || prev == b'\n' || CANDIDATES.contains(&prev)) {
                    quoted = true;
                    closed = false;
                } else {
                    closed = false;
                    if let Some(i) = CANDIDATES.iter().position(|&c| c == b) {
                        row[i] += 1;
                    }
                }
                prev = b;
            }
            from = buf.len();
            if !quoted || read_record(&mut reader, &mut buf)? == 0 {
                break;
            }
        }
        for (i, &count) in row.iter().enumerate() {
            counts[i] += count;
            if count == 0 {
                in_every_line[i] = false;
            }
        }
    }
    if records == 0 {
        return Ok(TxtSniff::Empty);
    }
    let best = (0..CANDIDATES.len())
        .filter(|&i| in_every_line[i])
        .max_by_key(|&i| {
            (
                Some(CANDIDATES[i]) == preferred,
                counts[i],
                std::cmp::Reverse(i),
            )
        });
    Ok(match best {
        Some(i) => TxtSniff::Delimited(CANDIDATES[i]),
        None => TxtSniff::NotDelimited,
    })
}

pub fn txt_looks_non_tabular(path: &Path, csv: &CsvOptions) -> Result<bool, IqlebError> {
    if InputFormat::from_path(path)? != InputFormat::Txt
        || csv.delimiter.is_some()
        || csv.fixed_widths.is_some()
    {
        return Ok(false);
    }
    Ok(sniff_file(path, None, csv)? == TxtSniff::NotDelimited)
}

fn fixed_layout(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
) -> Result<Option<InputFormat>, IqlebError> {
    match (format, csv.fixed_widths.is_some()) {
        (InputFormat::Fwf | InputFormat::Txt, true) => Ok(Some(InputFormat::Txt)),
        (InputFormat::Fwf, false) => Err(IqlebError::read_detail(
            path,
            Detail::not_read_as_table(
                "a fixed-width file needs its column layout: widths such as 10,5,8, or start-end pairs such as 1-10,11-15 (--fixed-widths on the command line)",
            ),
        )),
        _ => Ok(None),
    }
}

pub fn offered_format(declared: InputFormat, refined: InputFormat) -> InputFormat {
    if declared == InputFormat::Fwf {
        declared
    } else {
        refined
    }
}

fn sniff_ttml(path: &Path, csv: &CsvOptions) -> bool {
    let Ok(crate::read::TextInput { reader, .. }) =
        open_text(path, TextSource::Delimited(csv.encoding))
    else {
        return false;
    };
    let mut head = Vec::new();
    reader
        .take(SNIFF_MAX_BYTES)
        .read_to_end(&mut head)
        .is_ok_and(|_| crate::subtitle::looks_like_ttml(&String::from_utf8_lossy(&head)))
}

fn refine_xml_captions(path: &Path, format: InputFormat, csv: &CsvOptions) -> InputFormat {
    match format == InputFormat::Xml && sniff_ttml(path, csv) {
        true => InputFormat::Ttml,
        false => format,
    }
}

pub fn refine_format(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
) -> Result<InputFormat, IqlebError> {
    if refine_xml_captions(path, format, csv) == InputFormat::Ttml {
        return Ok(InputFormat::Ttml);
    }
    if let Some(fixed) = fixed_layout(path, format, csv)? {
        return Ok(fixed);
    }
    let refined = refine_format_as_document(path, format, csv)?;
    if refined != format && lists_single_words(path, csv)? {
        return Ok(format);
    }
    Ok(refined)
}

fn refine_format_as_document(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
) -> Result<InputFormat, IqlebError> {
    if format != InputFormat::Txt || csv.delimiter.is_some() {
        return Ok(format);
    }
    Ok(match sniff_file(path, None, csv)? {
        TxtSniff::NotDelimited => InputFormat::PlainText,
        TxtSniff::Empty if holds_no_text(path, csv)? => InputFormat::PlainText,
        _ => format,
    })
}

fn holds_no_text(path: &Path, csv: &CsvOptions) -> Result<bool, IqlebError> {
    let crate::read::TextInput { mut reader, trip } =
        open_text(path, TextSource::Delimited(csv.input_encoding(path)))?;
    reader
        .fill_buf()
        .map(<[u8]>::is_empty)
        .map_err(|e| trip.promote(IqlebError::io(path, e)))
}

fn lists_single_words(path: &Path, csv: &CsvOptions) -> Result<bool, IqlebError> {
    let crate::read::TextInput { reader, trip } =
        open_text(path, TextSource::Delimited(csv.input_encoding(path)))?;
    single_words(reader.take(SNIFF_MAX_BYTES), csv)
        .map_err(|e| trip.promote(IqlebError::io(path, e)))
}

fn single_words(mut reader: impl BufRead, csv: &CsvOptions) -> std::io::Result<bool> {
    let quote = csv.quote.unwrap_or(b'"');
    let mut buf = Vec::new();
    let mut records = 0usize;
    let mut quoted = false;
    while records < SNIFF_LINES {
        buf.clear();
        if read_record(&mut reader, &mut buf)? == 0 {
            break;
        }
        if !quoted && csv.comment.is_some() && buf.first().copied() == csv.comment {
            continue;
        }
        if !quoted && buf.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        for c in String::from_utf8_lossy(&buf).trim().chars() {
            if u8::try_from(c) == Ok(quote) {
                quoted = !quoted;
            } else if !quoted
                && (c.is_whitespace() || u8::try_from(c).is_ok_and(|b| CANDIDATES.contains(&b)))
            {
                return Ok(false);
            }
        }
        records += 1;
    }
    Ok(records > 0)
}

fn is_compressed_tar(format: InputFormat) -> bool {
    matches!(
        format,
        InputFormat::TarGz | InputFormat::TarZst | InputFormat::TarXz | InputFormat::TarBz2
    )
}

pub fn refine_format_for(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
    to: Option<OutputFormat>,
) -> Result<InputFormat, IqlebError> {
    if matches!(
        to,
        Some(OutputFormat::Zip | OutputFormat::Tar | OutputFormat::SevenZ)
    ) {
        let single_file = match Compression::from_path(path) {
            Compression::Gzip => Some(InputFormat::Gzip),
            Compression::Zstd => Some(InputFormat::Zstd),
            Compression::Xz => Some(InputFormat::Xz),
            Compression::Bzip2 => Some(InputFormat::Bzip2),
            Compression::None | Compression::Lzma => None,
        };
        if let Some(single_file) = single_file.filter(|_| !is_compressed_tar(format)) {
            return Ok(single_file);
        }
    }
    if refine_xml_captions(path, format, csv) == InputFormat::Ttml {
        return Ok(InputFormat::Ttml);
    }
    if let Some(fixed) = fixed_layout(path, format, csv)? {
        return Ok(fixed);
    }
    match to {
        Some(
            OutputFormat::Docx
            | OutputFormat::Markdown
            | OutputFormat::Html
            | OutputFormat::Epub
            | OutputFormat::Odt,
        ) if format == InputFormat::Txt && csv.delimiter.is_none() => {
            refine_format_as_document(path, format, csv)?;
            Ok(InputFormat::PlainText)
        }
        None
        | Some(
            OutputFormat::Docx
            | OutputFormat::Markdown
            | OutputFormat::PlainText
            | OutputFormat::Html
            | OutputFormat::Epub
            | OutputFormat::Odt,
        ) => refine_format_as_document(path, format, csv),
        _ => Ok(format),
    }
}

pub fn suggested_delimiter(path: &Path, csv: &CsvOptions) -> Result<Option<String>, IqlebError> {
    let own = match crate::read::csv::fixed_delimiter(InputFormat::from_path(path)?) {
        Some(own) if csv.delimiter.is_none() => own,
        _ => return Ok(None),
    };
    if sep_directive(path, csv)?.is_some() {
        return Ok(None);
    }
    Ok(detected_delimiter(path, own, csv)?
        .map(|found| char::from(found).escape_default().to_string()))
}

pub(crate) fn detected_delimiter(
    path: &Path,
    own: u8,
    csv: &CsvOptions,
) -> Result<Option<u8>, IqlebError> {
    Ok(match sniff_file(path, Some(own), csv)? {
        TxtSniff::Delimited(found) if found != own => Some(found),
        _ => None,
    })
}

#[cfg(test)]
mod tests;
