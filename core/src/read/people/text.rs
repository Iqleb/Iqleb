use super::iso_tables;
use crate::format::CodePage;
use crate::read::code_page::decode_byte;
use crate::read::transcode;

pub(super) fn windows_1252(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&byte| transcode::windows_1252(byte).unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

pub(super) enum Charset {
    Detect,
    Utf8,
    Latin1,
    Windows1252,
    Windows(CodePage),
    Iso(&'static [u16; 96]),
}

impl Charset {
    pub(super) fn parse(label: &str) -> Option<Self> {
        let label = label.trim().to_ascii_lowercase();
        if let Some(part) = iso_part(&label) {
            return match part {
                1 => Some(Self::Latin1),
                _ => iso_table(part).map(Self::Iso),
            };
        }
        match label.as_str() {
            "" => Some(Self::Detect),
            "utf-8" | "utf8" | "us-ascii" | "ascii" => Some(Self::Utf8),
            "latin1" | "latin-1" | "l1" => Some(Self::Latin1),
            "windows-1252" | "cp1252" | "x-ansi" => Some(Self::Windows1252),
            "windows-874" | "cp874" => Some(Self::Windows(CodePage::Windows874)),
            "windows-1250" | "cp1250" => Some(Self::Windows(CodePage::Windows1250)),
            "windows-1251" | "cp1251" => Some(Self::Windows(CodePage::Windows1251)),
            "windows-1253" | "cp1253" => Some(Self::Windows(CodePage::Windows1253)),
            "windows-1254" | "cp1254" => Some(Self::Windows(CodePage::Windows1254)),
            "windows-1255" | "cp1255" => Some(Self::Windows(CodePage::Windows1255)),
            "windows-1256" | "cp1256" => Some(Self::Windows(CodePage::Windows1256)),
            "windows-1257" | "cp1257" => Some(Self::Windows(CodePage::Windows1257)),
            _ => None,
        }
    }

    pub(super) fn decode(&self, bytes: &[u8]) -> String {
        match self {
            Self::Detect | Self::Utf8 => match std::str::from_utf8(bytes) {
                Ok(text) => text.to_owned(),
                Err(_) => windows_1252(bytes),
            },
            Self::Latin1 => bytes.iter().map(|&byte| char::from(byte)).collect(),
            Self::Windows1252 => windows_1252(bytes),
            Self::Windows(page) => bytes
                .iter()
                .map(|&byte| decode_byte(*page, byte).unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect(),
            Self::Iso(table) => bytes
                .iter()
                .map(|&byte| match byte {
                    0xA0.. => match table[usize::from(byte - 0xA0)] {
                        iso_tables::UNMAPPED => char::REPLACEMENT_CHARACTER,
                        unit => {
                            char::from_u32(u32::from(unit)).unwrap_or(char::REPLACEMENT_CHARACTER)
                        }
                    },
                    _ => char::from(byte),
                })
                .collect(),
        }
    }
}

fn iso_part(label: &str) -> Option<u8> {
    let digits = ["iso-8859-", "iso8859-", "iso_8859-"]
        .iter()
        .find_map(|prefix| label.strip_prefix(prefix))?;
    digits.parse().ok()
}

fn iso_table(part: u8) -> Option<&'static [u16; 96]> {
    match part {
        2 => Some(&iso_tables::ISO_8859_2),
        3 => Some(&iso_tables::ISO_8859_3),
        4 => Some(&iso_tables::ISO_8859_4),
        5 => Some(&iso_tables::ISO_8859_5),
        6 => Some(&iso_tables::ISO_8859_6),
        7 => Some(&iso_tables::ISO_8859_7),
        8 => Some(&iso_tables::ISO_8859_8),
        9 => Some(&iso_tables::ISO_8859_9),
        10 => Some(&iso_tables::ISO_8859_10),
        11 => Some(&iso_tables::ISO_8859_11),
        13 => Some(&iso_tables::ISO_8859_13),
        14 => Some(&iso_tables::ISO_8859_14),
        15 => Some(&iso_tables::ISO_8859_15),
        16 => Some(&iso_tables::ISO_8859_16),
        _ => None,
    }
}

pub(super) fn decode_quoted_printable(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        let pair = bytes
            .get(at + 1..at + 3)
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (byte, pair) {
            (b'=', Some(decoded)) => {
                out.push(decoded);
                at += 3;
            }
            _ => {
                out.push(byte);
                at += 1;
            }
        }
    }
    out
}

pub(super) fn unescape(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

pub(super) fn split_unescaped(value: &str, separator: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut escaped = false;
    for (at, c) in value.char_indices() {
        match (escaped, c) {
            (true, _) => escaped = false,
            (false, '\\') => escaped = true,
            (false, c) if c == separator => {
                parts.push(&value[start..at]);
                start = at + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&value[start..]);
    parts
}
