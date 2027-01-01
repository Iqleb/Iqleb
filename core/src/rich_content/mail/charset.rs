use std::collections::BTreeMap;

use crate::format::CodePage;
use crate::read::code_page::decode_byte;

use super::super::html::decode_labelled;
use super::header;

const MAX_LABEL_CHARS: usize = 32;
const MAX_LABELS: usize = 16;

pub(super) struct Decoded {
    pub text: String,
    pub replaced: usize,
    pub supported: bool,
}

#[derive(Clone, Default)]
pub(super) struct Losses {
    pub unsupported: BTreeMap<String, usize>,
    pub replaced: BTreeMap<String, usize>,
    pub assumed: bool,
}

impl Losses {
    pub(super) fn merge(&mut self, other: Self) {
        self.assumed |= other.assumed;
        for (label, count) in other.unsupported {
            add(&mut self.unsupported, label, count);
        }
        for (label, count) in other.replaced {
            add(&mut self.replaced, label, count);
        }
    }

    pub(super) fn guess(&mut self, text: &str) {
        self.assumed |= !text.is_ascii();
        let replaced = text.matches('\u{FFFD}').count();
        if replaced > 0 {
            add(&mut self.replaced, "windows-1252".to_owned(), replaced);
        }
    }

    pub(super) fn record(&mut self, label: &str, decoded: &Decoded) {
        let label: String = header::clean(label)
            .trim()
            .chars()
            .take(MAX_LABEL_CHARS)
            .collect::<String>()
            .to_ascii_lowercase();
        if !decoded.supported {
            add(&mut self.unsupported, label.clone(), 1);
        }
        if decoded.replaced > 0 {
            add(&mut self.replaced, label, decoded.replaced);
        }
    }
}

fn add(counts: &mut BTreeMap<String, usize>, label: String, count: usize) {
    if counts.len() < MAX_LABELS || counts.contains_key(&label) {
        *counts.entry(label).or_default() += count;
    }
}

pub(super) fn decode(label: &str, bytes: &[u8]) -> Decoded {
    let cleaned = label.trim().trim_matches('"').to_ascii_lowercase();
    let decoded = match cleaned.as_str() {
        "iso-8859-6" | "iso8859-6" | "iso_8859-6" | "iso-8859-6-i" | "iso-8859-6-e" => {
            Some(decode_page(CodePage::Iso8859_6, bytes))
        }
        "iso-8859-8" | "iso8859-8" | "iso_8859-8" | "iso-8859-8-i" | "iso-8859-8-e" => {
            Some(decode_page(CodePage::Windows1255, bytes))
        }
        other => decode_labelled(other, bytes).or_else(|| decode_other(other, bytes)),
    };
    match decoded {
        Some((text, replaced)) => Decoded {
            text,
            replaced,
            supported: true,
        },
        None => lossy_ascii(bytes),
    }
}

pub(super) fn decode_undeclared(bytes: &[u8]) -> (Decoded, bool) {
    if std::str::from_utf8(bytes).is_ok() {
        return (decode("utf-8", bytes), false);
    }
    (decode("windows-1252", bytes), true)
}

pub(super) fn decode_header(bytes: &[u8], declared: Option<&str>) -> (String, bool) {
    let (guess, assumed) = decode_undeclared(bytes);
    let exact = declared
        .filter(|_| assumed)
        .and_then(|label| decode_exactly(label, bytes));
    match exact {
        Some(text) => (text, false),
        None => (guess.text, assumed),
    }
}

pub(super) fn names_ascii(label: &str) -> bool {
    ["us-ascii", "ascii", "ansi_x3.4-1968"]
        .iter()
        .any(|name| label.eq_ignore_ascii_case(name))
}

fn decode_exactly(label: &str, bytes: &[u8]) -> Option<String> {
    let extends_ascii = decode(label, b"Az09").text == "Az09";
    let decoded = decode(label, bytes);
    let readable = !decoded
        .text
        .contains(|c| matches!(c, '\u{80}'..='\u{9F}' | '\u{FFFD}'));
    (!names_ascii(label.trim()) && extends_ascii && readable).then_some(decoded.text)
}

pub(super) fn starts_each_word_in_ascii(label: &str) -> bool {
    label.to_ascii_lowercase().starts_with("iso-2022-") || label.eq_ignore_ascii_case("csiso2022jp")
}

fn decode_page(page: CodePage, bytes: &[u8]) -> (String, usize) {
    let mut text = String::new();
    let mut replaced = 0;
    for &byte in bytes {
        text.push(decode_byte(page, byte).unwrap_or_else(|| {
            replaced += 1;
            '\u{FFFD}'
        }));
    }
    (text, replaced)
}

fn decode_other(label: &str, bytes: &[u8]) -> Option<(String, usize)> {
    let extended_japanese = label.starts_with("iso-2022-jp-");
    let known = match label {
        _ if extended_japanese => "iso-2022-jp",
        "cp874" => "windows-874",
        "cp932" => "windows-31j",
        "cp936" => "gbk",
        "cp949" | "uhc" => "windows-949",
        "cp950" => "big5",
        _ => label,
    };
    let encoding = encoding_rs::Encoding::for_label_no_replacement(known.as_bytes())
        .filter(|encoding| *encoding != encoding_rs::X_USER_DEFINED)?;
    let (text, _) = encoding.decode_without_bom_handling(bytes);
    let replaced = text.matches('\u{FFFD}').count();
    (replaced == 0 || !extended_japanese).then(|| (text.into_owned(), replaced))
}

fn lossy_ascii(bytes: &[u8]) -> Decoded {
    let mut text = String::new();
    let mut replaced = 0;
    let mut escape: Option<Vec<u8>> = None;
    let mut shifted = false;
    for &byte in bytes {
        if let Some(mut sequence) = escape.take() {
            match byte {
                b' '..=b'/' => {
                    sequence.push(byte);
                    escape = Some(sequence);
                    continue;
                }
                b'0'..=b'~' => {
                    match sequence.as_slice() {
                        b"$" | b"$(" => shifted = true,
                        b"(" => shifted = byte == b'I',
                        _ => {}
                    }
                    continue;
                }
                _ => {}
            }
        }
        match byte {
            b'\n' => {
                shifted = false;
                text.push('\n');
            }
            0x1B => escape = Some(Vec::new()),
            0x0E => shifted = true,
            0x0F => shifted = false,
            _ if byte.is_ascii() && !shifted => text.push(char::from(byte)),
            _ => {
                replaced += 1;
                text.push('\u{FFFD}');
            }
        }
    }
    Decoded {
        text,
        replaced,
        supported: false,
    }
}
