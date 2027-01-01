use std::fs::File;
use std::io::Read;
use std::path::Path;

use super::super::code_page::decode_byte;
use super::super::encoding;
use super::super::transcode::windows_1252;
use crate::format::{CodePage, Compression, CsvOptions, InputEncoding, InputFormat};

pub(crate) const SAMPLE_BYTES: usize = 64 * 1024;
const HEAD_BYTES: usize = 1024;
const ARTICLE: [u8; 2] = [0xC7, 0xE1];
const MAC_ROMAN_E_ACUTE: u8 = 0x8E;
const LINE_BEFORE: usize = 30;
const LINE_CHARS: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodingChoice {
    pub encoding: InputEncoding,
    pub line: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reading {
    Latin,
    Arabic { article: bool },
    Neutral,
    Other,
}

fn delimited(format: InputFormat) -> bool {
    matches!(
        format,
        InputFormat::Csv | InputFormat::Tsv | InputFormat::Psv | InputFormat::Txt
    )
}

fn guessable(format: InputFormat) -> bool {
    delimited(format)
        || matches!(
            format,
            InputFormat::PlainText
                | InputFormat::Srt
                | InputFormat::Vtt
                | InputFormat::Lrc
                | InputFormat::Sbv
                | InputFormat::MicroDvd
                | InputFormat::Ass
                | InputFormat::Ssa
        )
}

pub(crate) fn text_encoding(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
) -> Option<InputEncoding> {
    csv.encoding
        .or_else(|| detected_encoding(path, format, csv))
}

pub fn detected_encoding(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
) -> Option<InputEncoding> {
    match (guessable(format), csv.encoding) {
        (true, None) => csv.input_encoding(path),
        _ => None,
    }
}

pub fn encoding_in_use(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
) -> Option<InputEncoding> {
    delimited(format).then(|| {
        super::super::transcoding(path, csv.input_encoding(path)).unwrap_or(InputEncoding::Utf8)
    })
}

pub fn encoding_choices(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
) -> Option<[EncodingChoice; 2]> {
    if detected_encoding(path, format, csv)? != InputEncoding::Windows1252 {
        return None;
    }
    central_european_choices(whole_runs(&read_sample(path)?))
}

fn central_european_choices(sample: &[u8]) -> Option<[EncodingChoice; 2]> {
    let central = |byte| decode_byte(CodePage::Windows1250, byte);
    let differs = |at: usize| match (windows_1252(sample[at]), central(sample[at])) {
        (Some(west), Some(east)) => {
            let starts_word = !matches!(west, '¡' | '¿')
                && sample.get(at + 1).is_some_and(u8::is_ascii_alphabetic);
            west != east && east.is_alphabetic() && (west.is_alphabetic() || starts_word)
        }
        _ => false,
    };
    if sample.iter().any(|&byte| central(byte).is_none()) {
        return None;
    }
    let at = (0..sample.len()).find(|&at| differs(at))?;
    let line_break = |byte: &u8| matches!(byte, b'\r' | b'\n');
    let start = sample[..at]
        .iter()
        .rposition(line_break)
        .map_or(0, |i| i + 1);
    let start = start.max(at.saturating_sub(LINE_BEFORE));
    let end = sample[at..]
        .iter()
        .position(line_break)
        .map_or(sample.len(), |i| at + i);
    let line = &sample[start..end.min(start + LINE_CHARS)];
    Some([
        EncodingChoice {
            encoding: InputEncoding::Windows1252,
            line: line.iter().filter_map(|&byte| windows_1252(byte)).collect(),
        },
        EncodingChoice {
            encoding: InputEncoding::CodePage(CodePage::Windows1250),
            line: line.iter().filter_map(|&byte| central(byte)).collect(),
        },
    ])
}

pub(crate) fn guessed_encoding(path: &Path) -> Option<InputEncoding> {
    if Compression::from_path(path).is_compressed() {
        return None;
    }
    guess(&read_sample(path)?, path)
}

fn read_sample(path: &Path) -> Option<Vec<u8>> {
    let mut sample = Vec::new();
    File::open(path)
        .ok()?
        .take(SAMPLE_BYTES as u64)
        .read_to_end(&mut sample)
        .ok()?;
    Some(sample)
}

fn whole_runs(sample: &[u8]) -> &[u8] {
    match sample.len() == SAMPLE_BYTES {
        true => &sample[..sample.iter().rposition(|&b| b < 0x80).map_or(0, |i| i + 1)],
        false => sample,
    }
}

pub(crate) fn guess(sample: &[u8], path: &Path) -> Option<InputEncoding> {
    let head = &sample[..sample.len().min(HEAD_BYTES)];
    if encoding::detect_undeclared_utf16(head).is_some()
        || encoding::detect_undeclared_utf32(head).is_some()
        || encoding::detect_binary_format(head, || (Vec::new(), 0)).is_some()
        || encoding::detect_unannounced_compression(head, path).is_some()
    {
        return None;
    }
    match std::str::from_utf8(sample) {
        Ok(_) => return None,
        Err(error) if error.error_len().is_none() => return None,
        Err(_) => {}
    }
    classify(whole_runs(sample))
}

fn classify(sample: &[u8]) -> Option<InputEncoding> {
    let chunks: Vec<&[u8]> = sample
        .chunk_by(|a, b| (*a >= 0x80) == (*b >= 0x80))
        .collect();
    let mut readings = Vec::new();
    for (at, run) in chunks.iter().enumerate() {
        if run[0] < 0x80 {
            continue;
        }
        let before = at.checked_sub(1).and_then(|i| chunks[i].last().copied());
        let after = chunks.get(at + 1).and_then(|next| next.first().copied());
        readings.push(reading(run, before, after));
    }
    if readings.contains(&Reading::Other) {
        return None;
    }
    let latin = readings.contains(&Reading::Latin);
    let arabic = readings.iter().any(|r| matches!(r, Reading::Arabic { .. }));
    match (latin, arabic) {
        (true, false) if sample.iter().all(|&b| windows_1252(b).is_some()) => {
            Some(InputEncoding::Windows1252)
        }
        (false, true) if readings.contains(&Reading::Arabic { article: true }) => {
            Some(InputEncoding::CodePage(CodePage::Windows1256))
        }
        _ => None,
    }
}

fn reading(run: &[u8], before: Option<u8>, after: Option<u8>) -> Reading {
    if run[0] == MAC_ROMAN_E_ACUTE && before.is_some_and(|b| b.is_ascii_lowercase()) {
        return Reading::Other;
    }
    let letter = |byte: Option<u8>| byte.is_some_and(|b| b.is_ascii_alphabetic());
    let glued = letter(before) || letter(after);
    if glued && run.iter().all(|&b| western_letter(b)) {
        Reading::Latin
    } else if !glued && run.len() >= 2 && run.iter().all(|&b| arabic_letter(b)) {
        Reading::Arabic {
            article: run.windows(2).any(|pair| pair == ARTICLE),
        }
    } else if run.len() >= 2 || (letter(before) && letter(after)) {
        Reading::Other
    } else {
        Reading::Neutral
    }
}

fn western_letter(byte: u8) -> bool {
    windows_1252(byte)
        .is_some_and(|c| c.is_alphabetic() && !matches!(c, 'ƒ' | 'ð' | 'Ð' | 'ý' | 'Ý' | 'þ' | 'Þ'))
}

fn arabic_letter(byte: u8) -> bool {
    decode_byte(CodePage::Windows1256, byte).is_some_and(|c| ('\u{0600}'..='\u{06FF}').contains(&c))
}
