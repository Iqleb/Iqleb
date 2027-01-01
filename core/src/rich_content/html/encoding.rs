use crate::format::CodePage;
use crate::read::code_page::decode_byte;
use crate::read::transcode::windows_1252;

const PRESCAN_BYTES: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Charset {
    Utf8,
    Utf16Le,
    Utf16Be,
    Windows1252,
    CodePage(CodePage),
}

impl Charset {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Utf16Le => "utf-16le",
            Self::Utf16Be => "utf-16be",
            Self::Windows1252 => "windows-1252",
            Self::CodePage(page) => page.tag(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EncodingSource {
    ByteOrderMark,
    Declared,
    Detected,
    Assumed,
}

pub(super) struct Decoded {
    pub text: String,
    pub charset: Charset,
    pub source: EncodingSource,
    pub replaced: usize,
}

pub(super) enum EncodingError {
    Unsupported(String),
}

enum Label {
    Supported(Charset),
    Unsupported,
    Unknown,
}

pub(super) fn decode(bytes: &[u8]) -> Result<Decoded, EncodingError> {
    let (charset, source, body) = choose(bytes)?;
    let (text, replaced) = decode_with(charset, body);
    Ok(Decoded {
        text,
        charset,
        source,
        replaced,
    })
}

fn decode_with(charset: Charset, body: &[u8]) -> (String, usize) {
    match charset {
        Charset::Utf8 => decode_utf8(body),
        Charset::Utf16Le => decode_utf16(body, u16::from_le_bytes),
        Charset::Utf16Be => decode_utf16(body, u16::from_be_bytes),
        Charset::Windows1252 => decode_single_byte(body, windows_1252),
        Charset::CodePage(page) => decode_single_byte(body, |byte| decode_byte(page, byte)),
    }
}

pub(crate) fn decode_labelled(label: &str, bytes: &[u8]) -> Option<(String, usize)> {
    match classify(label) {
        Label::Supported(charset) => Some(decode_with(charset, bytes)),
        Label::Unsupported | Label::Unknown => None,
    }
}

fn choose(bytes: &[u8]) -> Result<(Charset, EncodingSource, &[u8]), EncodingError> {
    if let Some(body) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return Ok((Charset::Utf8, EncodingSource::ByteOrderMark, body));
    }
    if let Some(body) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return Ok((Charset::Utf16Le, EncodingSource::ByteOrderMark, body));
    }
    if let Some(body) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return Ok((Charset::Utf16Be, EncodingSource::ByteOrderMark, body));
    }
    if let Some(label) = prescan(bytes) {
        match classify(&label) {
            Label::Supported(Charset::Utf16Le | Charset::Utf16Be) => {
                return Ok((Charset::Utf8, EncodingSource::Declared, bytes));
            }
            Label::Supported(charset) => return Ok((charset, EncodingSource::Declared, bytes)),
            Label::Unsupported => return Err(EncodingError::Unsupported(label)),
            Label::Unknown => {}
        }
    }
    if std::str::from_utf8(bytes).is_ok() {
        return Ok((Charset::Utf8, EncodingSource::Detected, bytes));
    }
    Ok((Charset::Windows1252, EncodingSource::Assumed, bytes))
}

fn decode_utf8(bytes: &[u8]) -> (String, usize) {
    let mut text = String::new();
    let mut replaced = 0;
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        if !chunk.invalid().is_empty() {
            text.push('\u{FFFD}');
            replaced += 1;
        }
    }
    (text, replaced)
}

fn decode_utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> (String, usize) {
    let units = bytes.as_chunks::<2>().0.iter().map(|&pair| unit(pair));
    let mut replaced = usize::from(bytes.len() % 2 == 1);
    let mut text = String::new();
    for decoded in char::decode_utf16(units) {
        text.push(decoded.unwrap_or_else(|_| {
            replaced += 1;
            '\u{FFFD}'
        }));
    }
    if bytes.len() % 2 == 1 {
        text.push('\u{FFFD}');
    }
    (text, replaced)
}

fn decode_single_byte(bytes: &[u8], map: impl Fn(u8) -> Option<char>) -> (String, usize) {
    let mut text = String::new();
    let mut replaced = 0;
    for &byte in bytes {
        text.push(map(byte).unwrap_or_else(|| {
            replaced += 1;
            '\u{FFFD}'
        }));
    }
    (text, replaced)
}

fn classify(label: &str) -> Label {
    let label = label.trim_matches(|c: char| c.is_ascii_whitespace());
    let lowered = label.to_ascii_lowercase();
    let page = |page| Label::Supported(Charset::CodePage(page));
    match lowered.as_str() {
        "utf-8" | "utf8" | "unicode-1-1-utf-8" | "unicode11utf8" | "unicode20utf8"
        | "x-unicode20utf8" => Label::Supported(Charset::Utf8),
        "utf-16" | "utf-16le" | "ucs-2" | "unicode" | "csunicode" | "iso-10646-ucs-2"
        | "unicodefeff" => Label::Supported(Charset::Utf16Le),
        "utf-16be" | "unicodefffe" => Label::Supported(Charset::Utf16Be),
        "windows-1252" | "cp1252" | "x-cp1252" | "ansi_x3.4-1968" | "ascii" | "us-ascii"
        | "iso-8859-1" | "iso8859-1" | "iso88591" | "iso_8859-1" | "iso_8859-1:1987"
        | "iso-ir-100" | "latin1" | "l1" | "cp819" | "ibm819" | "csisolatin1" => {
            Label::Supported(Charset::Windows1252)
        }
        "windows-1250" | "cp1250" | "x-cp1250" => page(CodePage::Windows1250),
        "windows-1251" | "cp1251" | "x-cp1251" => page(CodePage::Windows1251),
        "windows-1253" | "cp1253" | "x-cp1253" => page(CodePage::Windows1253),
        "windows-1254" | "cp1254" | "x-cp1254" | "iso-8859-9" | "latin5" => {
            page(CodePage::Windows1254)
        }
        "windows-1255" | "cp1255" | "x-cp1255" => page(CodePage::Windows1255),
        "windows-1256" | "cp1256" | "x-cp1256" => page(CodePage::Windows1256),
        "windows-1257" | "cp1257" | "x-cp1257" => page(CodePage::Windows1257),
        "windows-874" | "dos-874" | "iso-8859-11" | "tis-620" => page(CodePage::Windows874),
        other if is_known_unsupported(other) => Label::Unsupported,
        _ => Label::Unknown,
    }
}

fn is_known_unsupported(label: &str) -> bool {
    label.starts_with("iso-8859-")
        || label.starts_with("iso8859")
        || label.starts_with("iso-2022-")
        || label.starts_with("euc-")
        || label.starts_with("koi8")
        || label.starts_with("x-mac")
        || matches!(
            label,
            "gbk"
                | "gb2312"
                | "gb18030"
                | "big5"
                | "big5-hkscs"
                | "shift_jis"
                | "shift-jis"
                | "sjis"
                | "x-sjis"
                | "ms932"
                | "windows-31j"
                | "ks_c_5601-1987"
                | "windows-949"
                | "macintosh"
                | "mac"
                | "ibm866"
                | "cp866"
                | "utf-7"
                | "hz-gb-2312"
                | "arabic"
                | "hebrew"
                | "visual"
                | "logical"
                | "greek"
                | "cyrillic"
        )
}

fn prescan(bytes: &[u8]) -> Option<String> {
    let bytes = &bytes[..bytes.len().min(PRESCAN_BYTES)];
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at..].starts_with(b"<!--") {
            at = find(bytes, at + 2, b"-->")? + 3;
        } else if starts_with_tag(bytes, at, b"meta") {
            at += 5;
            let (attributes, next) = attributes(bytes, at);
            at = next;
            if let Some(label) = meta_charset(&attributes) {
                return Some(label);
            }
        } else if bytes[at] == b'<'
            && bytes
                .get(at + 1)
                .is_some_and(|&b| b.is_ascii_alphabetic() || b == b'/')
        {
            let start = at + 1 + usize::from(bytes[at + 1] == b'/');
            if bytes.get(start).is_some_and(u8::is_ascii_alphabetic) {
                at = start;
                while at < bytes.len() && !is_tag_end(bytes[at]) {
                    at += 1;
                }
                at = attributes(bytes, at).1;
            } else {
                at = find(bytes, at, b">")? + 1;
            }
        } else if bytes[at..].starts_with(b"<!") || bytes[at..].starts_with(b"<?") {
            at = find(bytes, at, b">")? + 1;
        } else {
            at += 1;
        }
    }
    None
}

fn starts_with_tag(bytes: &[u8], at: usize, name: &[u8]) -> bool {
    bytes.get(at) == Some(&b'<')
        && bytes
            .get(at + 1..at + 1 + name.len())
            .is_some_and(|candidate| candidate.eq_ignore_ascii_case(name))
        && bytes
            .get(at + 1 + name.len())
            .is_some_and(|&b| is_tag_end(b))
}

fn is_tag_end(byte: u8) -> bool {
    byte.is_ascii_whitespace() || byte == b'/' || byte == b'>'
}

fn find(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    bytes
        .get(from..)?
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|offset| from + offset)
}

fn attributes(bytes: &[u8], mut at: usize) -> (Vec<(String, String)>, usize) {
    let mut found: Vec<(String, String)> = Vec::new();
    loop {
        while at < bytes.len() && (bytes[at].is_ascii_whitespace() || bytes[at] == b'/') {
            at += 1;
        }
        if at >= bytes.len() {
            return (found, at);
        }
        if bytes[at] == b'>' {
            return (found, at + 1);
        }
        let name_start = at;
        while at < bytes.len() && bytes[at] != b'=' && !is_tag_end(bytes[at]) {
            at += 1;
        }
        let name = String::from_utf8_lossy(&bytes[name_start..at]).to_ascii_lowercase();
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        let mut value = String::new();
        if bytes.get(at) == Some(&b'=') {
            at += 1;
            while at < bytes.len() && bytes[at].is_ascii_whitespace() {
                at += 1;
            }
            match bytes.get(at) {
                Some(&quote @ (b'"' | b'\'')) => {
                    let start = at + 1;
                    let end = bytes[start.min(bytes.len())..]
                        .iter()
                        .position(|&b| b == quote)
                        .map_or(bytes.len(), |offset| start + offset);
                    value = String::from_utf8_lossy(&bytes[start.min(end)..end]).into_owned();
                    at = (end + 1).min(bytes.len());
                }
                _ => {
                    let start = at;
                    while at < bytes.len() && !bytes[at].is_ascii_whitespace() && bytes[at] != b'>'
                    {
                        at += 1;
                    }
                    value = String::from_utf8_lossy(&bytes[start..at]).into_owned();
                }
            }
        }
        if !found.iter().any(|(existing, _)| *existing == name) {
            found.push((name, value));
        }
    }
}

fn meta_charset(attributes: &[(String, String)]) -> Option<String> {
    let mut got_pragma = false;
    let mut need_pragma = None;
    let mut charset = None;
    for (name, value) in attributes {
        match name.as_str() {
            "http-equiv" if value.eq_ignore_ascii_case("content-type") => got_pragma = true,
            "content" if charset.is_none() => {
                if let Some(extracted) = charset_in_content(value) {
                    charset = Some(extracted);
                    need_pragma = Some(true);
                }
            }
            "charset" => {
                charset = Some(value.clone());
                need_pragma = Some(false);
            }
            _ => {}
        }
    }
    match need_pragma {
        Some(true) if !got_pragma => None,
        Some(_) => charset.filter(|label| !label.trim().is_empty()),
        None => None,
    }
}

fn charset_in_content(content: &str) -> Option<String> {
    let lowered = content.to_ascii_lowercase();
    let mut from = 0;
    while let Some(offset) = lowered[from..].find("charset") {
        let mut rest = content[from + offset + "charset".len()..].trim_start();
        from += offset + "charset".len();
        let Some(after_equals) = rest.strip_prefix('=') else {
            continue;
        };
        rest = after_equals.trim_start();
        let value = match rest.chars().next()? {
            quote @ ('"' | '\'') => rest[1..].split(quote).next()?,
            _ => rest.split([';', ' ', '\t', '\n', '\r', '\u{c}']).next()?,
        };
        return Some(value.to_owned());
    }
    None
}
