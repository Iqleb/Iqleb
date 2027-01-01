use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Range;

use crate::document_security::{SafetyCode, SafetyError};

use super::header;
use super::{Control, MAX_MAIL_MESSAGES};

const SEPARATOR: &[u8] = b"From ";

#[cfg(test)]
thread_local! {
    pub(super) static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(super) fn count_steps(bytes: usize) {
    STEPS.with(|steps| steps.set(steps.get() + bytes as u64));
}

pub(super) struct Segment {
    range: Range<usize>,
    framed: bool,
}

impl Segment {
    pub(super) fn message<'a>(&self, bytes: &'a [u8]) -> Cow<'a, [u8]> {
        let message = &bytes[self.range.clone()];
        if self.framed {
            return Cow::Borrowed(message);
        }
        unquote(message)
    }
}

pub(super) fn single(bytes: &[u8]) -> Cow<'_, [u8]> {
    if bytes.starts_with(SEPARATOR) {
        let after = memchr::memchr(b'\n', bytes).map_or(bytes.len(), |end| end + 1);
        return Cow::Borrowed(&bytes[after..]);
    }
    Cow::Borrowed(bytes)
}

fn line_end(bytes: &[u8], at: usize) -> usize {
    memchr::memchr(b'\n', &bytes[at..]).map_or(bytes.len(), |offset| at + offset + 1)
}

#[derive(Default)]
struct BlankRuns(BTreeMap<usize, usize>);

impl BlankRuns {
    fn separator_after(&mut self, bytes: &[u8], at: usize) -> Option<usize> {
        let next = self.end(bytes, at);
        let line_start = next == at || bytes[next - 1] == b'\n';
        (next == bytes.len() || line_start && bytes[next..].starts_with(SEPARATOR)).then_some(next)
    }

    fn end(&mut self, bytes: &[u8], at: usize) -> usize {
        if !bytes.get(at..at + 1).is_some_and(is_blank) {
            return at;
        }
        if let Some((_, end)) = self
            .0
            .range(..=at)
            .next_back()
            .filter(|(_, end)| at < **end)
        {
            return *end;
        }
        let blank = |byte: &&u8| matches!(byte, b'\r' | b'\n');
        let start = at - bytes[..at].iter().rev().take_while(blank).count();
        let end = at + bytes[at..].iter().take_while(blank).count();
        #[cfg(test)]
        count_steps(end - start);
        self.0.insert(start, end);
        end
    }
}

fn is_blank(line: &[u8]) -> bool {
    line.iter().all(|byte| matches!(byte, b'\r' | b'\n'))
}

pub(super) fn split(bytes: &[u8], control: &Control) -> Result<Vec<Segment>, SafetyError> {
    let mut segments = Vec::new();
    let mut blanks = BlankRuns::default();
    let mut separator = 0;
    let mut at = skip_blank_lines(bytes, 0);
    while at < bytes.len() {
        control.checkpoint()?;
        if segments.len() >= MAX_MAIL_MESSAGES {
            return Err(SafetyError::limit(
                "mbox-messages",
                "mailbox messages",
                segments.len() as u64 + 1,
                MAX_MAIL_MESSAGES as u64,
            ));
        }
        let start = if bytes[at..].starts_with(SEPARATOR) {
            line_end(bytes, at)
        } else {
            at
        };
        if separator <= start {
            separator = next_separator(bytes, start);
        }
        let (end, framed, next) = match framed_end(bytes, start, separator, &mut blanks) {
            Some((end, next)) => (end, true, next),
            None => (separator, false, separator),
        };
        segments.push(Segment {
            range: start..end,
            framed,
        });
        at = skip_blank_lines(bytes, next);
    }
    if segments.is_empty() {
        return Err(SafetyError::new(
            SafetyCode::UnsupportedContent,
            "mbox-split",
            "the mailbox holds no messages",
        ));
    }
    Ok(segments)
}

fn skip_blank_lines(bytes: &[u8], mut at: usize) -> usize {
    while at < bytes.len() {
        let end = line_end(bytes, at);
        #[cfg(test)]
        count_steps(end - at);
        if !is_blank(&bytes[at..end]) {
            break;
        }
        at = end;
    }
    at
}

fn next_separator(bytes: &[u8], from: usize) -> usize {
    let mut at = line_end(bytes, from);
    let mut previous_blank = from < bytes.len() && is_blank(&bytes[from..at]);
    while at < bytes.len() {
        let end = line_end(bytes, at);
        #[cfg(test)]
        count_steps(end - at);
        let line = &bytes[at..end];
        if previous_blank && line.starts_with(SEPARATOR) {
            return at;
        }
        previous_blank = is_blank(line);
        at = end;
    }
    bytes.len()
}

fn framed_end(
    bytes: &[u8],
    start: usize,
    separator: usize,
    blanks: &mut BlankRuns,
) -> Option<(usize, usize)> {
    let block = &bytes[start..separator];
    let (headers, body) = header::parse(block, false).ok()?;
    let ended = body < block.len() || block.ends_with(b"\n\n") || block.ends_with(b"\n\r\n");
    if !ended && separator < bytes.len() {
        return None;
    }
    let length: usize = std::str::from_utf8(headers.raw("content-length")?)
        .ok()?
        .trim()
        .parse()
        .ok()?;
    let end = start.checked_add(body)?.checked_add(length)?;
    if end <= start || end > bytes.len() {
        return None;
    }
    Some((end, blanks.separator_after(bytes, end)?))
}

fn unquote(message: &[u8]) -> Cow<'_, [u8]> {
    let mut output: Option<Vec<u8>> = None;
    let mut at = 0;
    while at < message.len() {
        let end = line_end(message, at);
        let line = &message[at..end];
        let quotes = line.iter().take_while(|&&byte| byte == b'>').count();
        let escaped = quotes > 0 && line[quotes..].starts_with(SEPARATOR);
        if escaped && output.is_none() {
            output = Some(message[..at].to_vec());
        }
        if let Some(buffer) = output.as_mut() {
            buffer.extend_from_slice(if escaped { &line[1..] } else { line });
        }
        at = end;
    }
    match output {
        Some(buffer) => Cow::Owned(buffer),
        None => Cow::Borrowed(message),
    }
}

#[cfg(test)]
mod tests;
