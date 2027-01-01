const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_value(byte: u8) -> Option<u32> {
    match byte {
        b'A'..=b'Z' => Some(u32::from(byte - b'A')),
        b'a'..=b'z' => Some(u32::from(byte - b'a') + 26),
        b'0'..=b'9' => Some(u32::from(byte - b'0') + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

pub(super) fn base64_decode(input: &[u8], limit: usize) -> Option<Vec<u8>> {
    let mut output = Vec::new();
    let mut accumulator = 0u32;
    let mut bits = 0u32;
    for &byte in input {
        if byte == b'=' {
            accumulator = 0;
            bits = 0;
        }
        let Some(value) = base64_value(byte) else {
            continue;
        };
        accumulator = (accumulator << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            if output.len() >= limit {
                return None;
            }
            output.push((accumulator >> bits) as u8);
            accumulator &= (1 << bits) - 1;
        }
    }
    Some(output)
}

fn base64_len(input: &[u8]) -> u64 {
    input
        .split(|byte| *byte == b'=')
        .map(|chunk| {
            let symbols = chunk
                .iter()
                .filter(|&&byte| base64_value(byte).is_some())
                .count() as u64;
            symbols * 6 / 8
        })
        .sum()
}

pub(super) fn base64_encode(input: &[u8]) -> String {
    let mut output = String::new();
    for chunk in input.chunks(3) {
        let triple = chunk.iter().enumerate().fold(0u32, |acc, (index, &byte)| {
            acc | u32::from(byte) << (16 - 8 * index)
        });
        for index in 0..4 {
            if index <= chunk.len() {
                let symbol = BASE64_ALPHABET[(triple >> (18 - 6 * index) & 63) as usize];
                output.push(char::from(symbol));
            } else {
                output.push('=');
            }
        }
    }
    output
}

const UUENCODE: [&str; 4] = ["x-uuencode", "x-uue", "uuencode", "x-uu"];

const MAX_UUENCODED_LINE_BYTES: usize = 45;

pub(super) fn is_known(encoding: &str) -> bool {
    UUENCODE.contains(&encoding)
        || matches!(
            encoding,
            "" | "binary"
                | "7bit"
                | "7-bit"
                | "7"
                | "7bits"
                | "8bit"
                | "8-bit"
                | "8"
                | "8bits"
                | "base64"
                | "quoted-printable"
                | "quoted"
        )
}

pub(super) fn decoded_len(input: &[u8], encoding: &str) -> Option<u64> {
    let mut length = 0;
    match encoding {
        "base64" => length = base64_len(input),
        "quoted-printable" | "quoted" => quoted_printable(input, |_| length += 1),
        _ if UUENCODE.contains(&encoding) => {
            if !uuencoded_lines(input, |count, _| length += count as u64) {
                return None;
            }
        }
        _ => length = input.len() as u64,
    }
    Some(length)
}

pub(super) fn decode(input: &[u8], encoding: &str, limit: usize) -> Option<Vec<u8>> {
    let mut output = Vec::new();
    match encoding {
        "base64" => return base64_decode(input, limit),
        "quoted-printable" | "quoted" => quoted_printable(input, |byte| {
            if output.len() <= limit {
                output.push(byte);
            }
        }),
        _ if UUENCODE.contains(&encoding) => {
            uuencoded_lines(input, |count, symbols| {
                if output.len() <= limit {
                    for index in 0..count {
                        output.push(uuencoded_byte(symbols, index));
                    }
                }
            });
        }
        _ => output.extend_from_slice(input),
    }
    (output.len() <= limit).then_some(output)
}

fn uuencoded_lines(input: &[u8], mut line: impl FnMut(usize, &[u8])) -> bool {
    let mut rows = input
        .split(|byte| *byte == b'\n')
        .map(|row| row.strip_suffix(b"\r").unwrap_or(row))
        .filter(|row| !row.trim_ascii_end().is_empty());
    match rows.next() {
        None => return true,
        Some(row) if !row.starts_with(b"begin ") => return false,
        Some(_) => {}
    }
    for row in rows.by_ref() {
        if row.trim_ascii_end() == b"end" {
            break;
        }
        let count = usize::from(row[0].wrapping_sub(b' ') & 63);
        let needed = (count * 4).div_ceil(3);
        if count > MAX_UUENCODED_LINE_BYTES
            || row.len() + 3 < needed
            || row.trim_ascii_end().len() > count.div_ceil(3) * 4 + 2
            || !row
                .iter()
                .take(1 + needed)
                .all(|byte| matches!(byte, b' '..=b'`'))
        {
            return false;
        }
        line(count, &row[1..]);
    }
    rows.next().is_none()
}

fn uuencoded_byte(symbols: &[u8], index: usize) -> u8 {
    let bits = |at: usize| {
        symbols
            .get(at)
            .map_or(0, |symbol| u16::from(symbol.wrapping_sub(b' ') & 63))
    };
    let at = index + index / 3;
    ((bits(at) << 6 | bits(at + 1)) >> (4 - 2 * (index % 3))) as u8
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

fn hex_pair(input: &[u8], at: usize) -> Option<u8> {
    Some(hex(*input.get(at)?)? << 4 | hex(*input.get(at + 1)?)?)
}

fn quoted_printable(input: &[u8], mut push: impl FnMut(u8)) {
    let mut at = 0;
    while at < input.len() {
        match input[at] {
            b'=' => {
                let mut end = at + 1;
                while matches!(input.get(end), Some(b' ' | b'\t')) {
                    end += 1;
                }
                if matches!(input.get(end), None | Some(b'\n')) {
                    at = end + 1;
                } else if input[end..].starts_with(b"\r\n") {
                    at = end + 2;
                } else if let Some(byte) = hex_pair(input, at + 1) {
                    push(byte);
                    at += 3;
                } else {
                    push(b'=');
                    at += 1;
                }
            }
            b' ' | b'\t' => {
                let mut end = at;
                while matches!(input.get(end), Some(b' ' | b'\t')) {
                    end += 1;
                }
                if matches!(input.get(end), None | Some(b'\r' | b'\n')) {
                    at = end;
                } else {
                    input[at..end].iter().copied().for_each(&mut push);
                    at = end;
                }
            }
            byte => {
                push(byte);
                at += 1;
            }
        }
    }
}

pub(super) fn q_decode(input: &[u8]) -> Vec<u8> {
    let mut output = Vec::new();
    let mut at = 0;
    while at < input.len() {
        match input[at] {
            b'_' => {
                output.push(b' ');
                at += 1;
            }
            b'=' => match hex_pair(input, at + 1) {
                Some(byte) => {
                    output.push(byte);
                    at += 3;
                }
                None => {
                    output.push(b'=');
                    at += 1;
                }
            },
            byte => {
                output.push(byte);
                at += 1;
            }
        }
    }
    output
}
