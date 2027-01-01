use std::fmt;

use crate::{InputEncoding, TextEncoding};

#[derive(Debug)]
pub(in crate::read) struct ByteOrderMark {
    pub(super) encoding: TextEncoding,
    pub(super) byte: u8,
}

impl fmt::Display for ByteOrderMark {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the file starts with a {} byte order mark",
            self.encoding
        )
    }
}

impl std::error::Error for ByteOrderMark {}

impl ByteOrderMark {
    pub(in crate::read) fn supported(&self) -> Option<InputEncoding> {
        match self.encoding {
            TextEncoding::Utf16Le => Some(InputEncoding::Utf16Le),
            TextEncoding::Utf16Be => Some(InputEncoding::Utf16Be),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub(in crate::read) struct UndeclaredUtf16 {
    pub(super) encoding: TextEncoding,
}

impl fmt::Display for UndeclaredUtf16 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the file looks like {} with no byte order mark",
            self.encoding
        )
    }
}

impl std::error::Error for UndeclaredUtf16 {}

pub(in crate::read) fn detect_byte_order_mark(head: &[u8]) -> Option<ByteOrderMark> {
    let (encoding, byte) = match head {
        [0x00, 0x00, 0xFE, 0xFF, ..] => (TextEncoding::Utf32Be, 0x00),
        [0xFF, 0xFE, 0x00, 0x00, ..] => (TextEncoding::Utf32Le, 0xFF),
        [0xFF, 0xFE, ..] => (TextEncoding::Utf16Le, 0xFF),
        [0xFE, 0xFF, ..] => (TextEncoding::Utf16Be, 0xFE),
        _ => return None,
    };
    Some(ByteOrderMark { encoding, byte })
}

pub(in crate::read) fn detect_undeclared_utf16(head: &[u8]) -> Option<UndeclaredUtf16> {
    let (mut even, mut odd) = (0usize, 0usize);
    for (i, _) in head.iter().enumerate().filter(|(_, &b)| b == 0) {
        if i % 2 == 0 {
            even += 1;
        } else {
            odd += 1;
        }
    }
    let fits = |nuls: usize, parity: usize| {
        nuls >= 2 && (nuls * 4 >= head.len() || holds_script_blocks(head, parity))
    };
    let encoding = match (even, odd) {
        (0, n) if fits(n, 1) => TextEncoding::Utf16Le,
        (n, 0) if fits(n, 0) => TextEncoding::Utf16Be,
        _ => return None,
    };
    Some(UndeclaredUtf16 { encoding })
}

fn holds_script_blocks(head: &[u8], parity: usize) -> bool {
    let high_bytes = head.iter().skip(parity).step_by(2);
    let blocks = high_bytes
        .clone()
        .filter(|b| matches!(b, 0x00..=0x08 | 0x0E..=0x1F))
        .count();
    let threshold = high_bytes.clone().count() * 3;
    if blocks * 4 >= threshold {
        return true;
    }
    let controls = high_bytes.filter(|&&b| b < 0x20).count();
    if controls * 4 < threshold {
        return false;
    }
    let raw_crlf = head
        .windows(2)
        .skip(1 - parity)
        .step_by(2)
        .any(|bytes| bytes == b"\r\n");
    if raw_crlf || looks_like_tsv(head) {
        return false;
    }
    let units = head.as_chunks::<2>().0.iter();
    let has_line_feed = units
        .clone()
        .any(|pair| pair[parity] == 0 && pair[1 - parity] == b'\n');
    has_line_feed
        && units
            .filter(|pair| {
                matches!(pair[parity], 0x09..=0x0D)
                    && !matches!(pair[1 - parity], b'\t' | b'\n' | b'\r')
            })
            .nth(1)
            .is_some()
}

fn looks_like_tsv(head: &[u8]) -> bool {
    let mut width = 0;
    let mut nul_cell = false;
    let mut crlf = true;
    let mut rows = 0;
    for raw in head.split_inclusive(|&byte| byte == b'\n') {
        let row = if let Some(line) = raw.strip_suffix(b"\n") {
            crlf &= line.ends_with(b"\r");
            line.strip_suffix(b"\r").unwrap_or(line)
        } else if head.len() == 1024 {
            raw.strip_suffix(b"\r").unwrap_or(raw)
        } else {
            raw
        };
        if row.contains(&b'\r') {
            return false;
        }
        let mut fields = row.split(|&byte| byte == b'\t');
        let count = fields.clone().count();
        if rows == 0 {
            if count < 2 {
                return false;
            }
            width = count;
        } else if count != width && !(head.len() == 1024 && !raw.ends_with(b"\n") && count < width)
        {
            return false;
        }
        nul_cell |= fields.any(|cell| cell == [0]);
        rows += 1;
    }
    let beside_text = |unit: &[u8; 2]| {
        matches!(
            unit,
            [b'\t' | b'\n', b' '..=u8::MAX] | [b' '..=u8::MAX, b'\t' | b'\n']
        )
    };
    rows >= 2 && (crlf || nul_cell && head.as_chunks::<2>().0.iter().any(beside_text))
}

pub(in crate::read) fn detect_json_utf16_by_first_unit(head: &[u8]) -> Option<UndeclaredUtf16> {
    let starts = |b: u8| matches!(b, b'[' | b'{' | b' ' | b'\t' | b'\n' | b'\r');
    let encoding = match head {
        [a, 0, b, 0, ..] if starts(*a) && *b != 0 => TextEncoding::Utf16Le,
        [0, a, 0, b, ..] if starts(*a) && *b != 0 => TextEncoding::Utf16Be,
        _ => return None,
    };
    Some(UndeclaredUtf16 { encoding })
}

pub(super) fn has_constant_lane(head: &[u8]) -> bool {
    (0..2).any(|parity| {
        let mut counts = [0usize; 256];
        let lane = head
            .iter()
            .skip(parity)
            .step_by(2)
            .filter(|&&b| b != 0)
            .inspect(|&&b| counts[usize::from(b)] += 1)
            .count();
        counts.iter().any(|&c| c * 10 >= lane * 9)
    })
}

pub(in crate::read) fn detect_undeclared_utf32(head: &[u8]) -> Option<UndeclaredUtf16> {
    let mut by_lane = [0usize; 4];
    for (i, _) in head.iter().enumerate().filter(|(_, &b)| b == 0) {
        by_lane[i % 4] += 1;
    }
    let nuls = by_lane.iter().sum::<usize>();
    let encoding = match by_lane {
        [0, a, b, c] if a > 0 && b > 0 && c > 0 && nuls * 2 >= head.len() => TextEncoding::Utf32Le,
        [a, b, c, 0] if a > 0 && b > 0 && c > 0 && nuls * 2 >= head.len() => TextEncoding::Utf32Be,
        _ => return None,
    };
    Some(UndeclaredUtf16 { encoding })
}
