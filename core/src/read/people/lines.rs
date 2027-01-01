use std::io::BufRead;
use std::path::Path;

use super::text::{decode_quoted_printable, Charset};
use crate::detail::Detail;
use crate::IqlebError;

pub(super) const MAX_PROPERTY_BYTES: usize = 1024 * 1024;

#[cfg(test)]
thread_local! {
    static HEADER_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) struct Property {
    pub(super) name: String,
    pub(super) header: String,
    pub(super) params: Vec<(String, String)>,
    pub(super) value: String,
    pub(super) line: usize,
    pub(super) binary: bool,
}

impl Property {
    pub(super) fn as_line(&self) -> String {
        let value = self.value.replace("\r\n", "\\n");
        format!("{}:{}", self.header, value.replace(['\n', '\r'], "\\n"))
    }

    pub(super) fn has_detail(&self) -> bool {
        let name = self.header.split(';').next().unwrap_or_default();
        name.contains('.')
            || self.params.iter().any(|(key, value)| {
                !key.eq_ignore_ascii_case("charset")
                    && !["quoted-printable", "8bit", "7bit"]
                        .iter()
                        .any(|applied| value.eq_ignore_ascii_case(applied))
            })
    }

    pub(super) fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

enum Physical {
    Line { truncated: bool },
    Eof,
}

pub(super) fn input_failure(path: &Path, error: std::io::Error) -> IqlebError {
    if !error
        .get_ref()
        .is_some_and(|inner| inner.is::<IqlebError>())
    {
        return crate::read::encoding::text_io_error(path, false, error);
    }
    match error
        .into_inner()
        .map(|inner| inner.downcast::<IqlebError>())
    {
        Some(Ok(wrapped)) => *wrapped,
        _ => unreachable!("an io error wrapping an IqlebError downcasts to it"),
    }
}

pub(super) struct Lines<R> {
    reader: R,
    path: std::path::PathBuf,
    peeked: Option<(Vec<u8>, bool)>,
    next_line: usize,
    binary: &'static [&'static str],
}

impl<R: BufRead> Lines<R> {
    pub(super) fn new(reader: R, path: &Path, binary: &'static [&'static str]) -> Self {
        Self {
            reader,
            path: path.to_path_buf(),
            peeked: None,
            next_line: 1,
            binary,
        }
    }

    fn read_physical(&mut self, out: &mut Vec<u8>) -> Result<Physical, IqlebError> {
        out.clear();
        let mut truncated = false;
        let mut any = false;
        loop {
            let buf = self
                .reader
                .fill_buf()
                .map_err(|e| input_failure(&self.path, e))?;
            if buf.is_empty() {
                return Ok(if any {
                    self.finish(out);
                    Physical::Line { truncated }
                } else {
                    Physical::Eof
                });
            }
            any = true;
            let end = memchr::memchr(b'\n', buf);
            let take = end.unwrap_or(buf.len());
            let room = MAX_PROPERTY_BYTES + 1 - out.len().min(MAX_PROPERTY_BYTES + 1);
            if take > room {
                truncated = true;
            }
            out.extend_from_slice(&buf[..take.min(room)]);
            let used = end.map_or(take, |at| at + 1);
            self.reader.consume(used);
            if end.is_some() {
                self.finish(out);
                return Ok(Physical::Line { truncated });
            }
        }
    }

    fn finish(&mut self, out: &mut Vec<u8>) {
        if out.last() == Some(&b'\r') {
            out.pop();
        }
        self.next_line += 1;
    }

    fn take_physical(&mut self) -> Result<Option<(Vec<u8>, bool, usize)>, IqlebError> {
        let line = self.next_line;
        if let Some((bytes, truncated)) = self.peeked.take() {
            return Ok(Some((bytes, truncated, line - 1)));
        }
        let mut bytes = Vec::new();
        Ok(match self.read_physical(&mut bytes)? {
            Physical::Eof => None,
            Physical::Line { truncated } => Some((bytes, truncated, line)),
        })
    }

    fn too_long(&self, line: usize) -> IqlebError {
        IqlebError::read_detail(
            &self.path,
            Detail::people_refused(format!(
                "line {line} holds a property larger than {} KiB, which Iqleb refuses",
                MAX_PROPERTY_BYTES / 1024
            )),
        )
    }

    pub(super) fn next_property(&mut self) -> Result<Option<Property>, IqlebError> {
        let (mut first, mut truncated, line) = loop {
            match self.take_physical()? {
                None => return Ok(None),
                Some((bytes, _, _)) if bytes.iter().all(u8::is_ascii_whitespace) => {}
                Some(found) => break found,
            }
        };
        let (mut scanned, mut quoted) = (0, false);
        let header_end = loop {
            if let Some(at) = header_end(&first, &mut scanned, &mut quoted) {
                break at;
            }
            match self.take_physical()? {
                Some((next, next_truncated, _)) if matches!(next.first(), Some(b' ' | b'\t')) => {
                    truncated |= next_truncated;
                    first.extend_from_slice(&next[1..]);
                    if truncated || first.len() > MAX_PROPERTY_BYTES {
                        return Err(self.too_long(line));
                    }
                }
                _ => {
                    return Err(IqlebError::read_detail(
                        &self.path,
                        Detail::people_refused(format!("line {line} is not a NAME:value property")),
                    ))
                }
            }
        };
        let header_bytes = &first[..header_end];
        let header = String::from_utf8_lossy(header_bytes).into_owned();
        let (name, params) = parse_header(&header);
        let binary = self.binary.contains(&name.as_str());
        let quoted_printable = params.iter().any(|(key, value)| {
            value.eq_ignore_ascii_case("quoted-printable")
                && (key.eq_ignore_ascii_case("encoding") || key.eq_ignore_ascii_case("type"))
        });
        if truncated && !binary {
            return Err(self.too_long(line));
        }
        let mut value = if binary {
            Vec::new()
        } else {
            first[header_end + 1..].to_vec()
        };
        while let Some((next, next_truncated, next_line)) = self.take_physical()? {
            let soft_break = quoted_printable && value.last() == Some(&b'=');
            if soft_break {
                value.pop();
                if next_truncated {
                    return Err(self.too_long(next_line));
                }
                value.extend_from_slice(&next);
            } else if matches!(next.first(), Some(b' ' | b'\t')) {
                if !binary {
                    if next_truncated {
                        return Err(self.too_long(next_line));
                    }
                    value.extend_from_slice(&next[1..]);
                }
            } else {
                self.peeked = Some((next, next_truncated));
                break;
            }
            if value.len() > MAX_PROPERTY_BYTES {
                return Err(self.too_long(line));
            }
        }
        let charset_label = params
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("charset"))
            .map_or("", |(_, label)| label.as_str());
        let charset = Charset::parse(charset_label).ok_or_else(|| {
            IqlebError::read_detail(
                &self.path,
                Detail::people_refused(format!(
                    "line {line} declares the character set {charset_label}, which Iqleb does not read (it carries UTF-8, US-ASCII, ISO-8859-1 to 16 and Windows code pages, not the multi-byte Shift_JIS, GBK or Big5); save the file as UTF-8"
                )),
            )
        })?;
        let value = if quoted_printable {
            charset.decode(&decode_quoted_printable(&value))
        } else {
            charset.decode(&value)
        };
        Ok(Some(Property {
            name,
            header,
            params,
            value,
            line,
            binary,
        }))
    }
}

fn header_end(line: &[u8], scanned: &mut usize, quoted: &mut bool) -> Option<usize> {
    for (at, &byte) in line.iter().enumerate().skip(*scanned) {
        #[cfg(test)]
        HEADER_STEPS.set(HEADER_STEPS.get() + 1);
        match byte {
            b'"' => *quoted = !*quoted,
            b':' if !*quoted => return Some(at),
            _ => {}
        }
    }
    *scanned = line.len();
    None
}

fn parse_header(header: &str) -> (String, Vec<(String, String)>) {
    let mut parts = split_params(header).into_iter();
    let full = parts.next().unwrap_or_default();
    let name = full
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_uppercase();
    let params = parts
        .map(|part| match part.split_once('=') {
            Some((key, value)) => (
                key.trim().to_owned(),
                value.trim().trim_matches('"').to_owned(),
            ),
            None => ("TYPE".to_owned(), part.trim().to_owned()),
        })
        .collect();
    (name, params)
}

fn split_params(header: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut quoted = false;
    for c in header.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                if let Some(part) = parts.last_mut() {
                    part.push(c);
                }
            }
            ';' if !quoted => parts.push(String::new()),
            _ => {
                if let Some(part) = parts.last_mut() {
                    part.push(c);
                }
            }
        }
    }
    parts
}

#[cfg(test)]
mod tests;
