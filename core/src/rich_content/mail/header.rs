use crate::document_security::{SafetyCode, SafetyError};

use super::charset::{self, Losses};
use super::transfer;
use super::{MAX_MAIL_FIELD_BYTES, MAX_MAIL_HEADER_BYTES, MAX_MAIL_HEADER_FIELDS};

const MAX_ENCODED_WORD_BYTES: usize = 512;
const MAX_CHARSET_LABEL_BYTES: usize = 64;
const NAME_SPECIALS: [char; 13] = [
    '(', ')', '<', '>', '[', ']', ':', ';', '@', '\\', ',', '.', '"',
];
const MAX_PARAMETERS: usize = 64;
const MAX_PARAMETER_PIECES: usize = 128;

#[derive(Default)]
pub(super) struct Headers {
    fields: Vec<(String, Vec<u8>)>,
    pub declared: Option<String>,
    pub malformed: usize,
}

impl Headers {
    pub(super) fn raw(&self, name: &str) -> Option<&[u8]> {
        self.fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value.as_slice())
    }

    pub(super) fn text(&self, name: &str, losses: &mut Losses) -> Option<String> {
        self.raw(name).map(|value| self.decode(name, value, losses))
    }

    pub(super) fn addresses(&self, name: &str, losses: &mut Losses) -> String {
        self.fields
            .iter()
            .filter(|(field, _)| field == name)
            .map(|(_, value)| self.decode(name, value, losses).trim().to_owned())
            .filter(|value| !value.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub(super) fn structured(&self, name: &str) -> Option<Structured> {
        self.raw(name).map(|value| {
            let (text, assumed) = self.read(value);
            Structured::parse(&text, assumed)
        })
    }

    fn read(&self, value: &[u8]) -> (String, bool) {
        let declared = self.declared.as_deref();
        if std::str::from_utf8(value).is_ok() {
            return charset::decode_header(value, declared);
        }
        charset::decode_header(&escape_raw_words(value), declared)
    }

    fn decode(&self, name: &str, value: &[u8], losses: &mut Losses) -> String {
        let (text, assumed) = self.read(value);
        if assumed {
            losses.guess(&text);
        }
        clean(&match name {
            "from" | "to" | "cc" => decode_addresses(&text, losses),
            _ => decode_words(&text, false, losses),
        })
    }

    pub(super) fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }
}

pub(super) fn parse(bytes: &[u8], require_fields: bool) -> Result<(Headers, usize), SafetyError> {
    let mut headers = Headers::default();
    let mut current: Option<(String, Vec<u8>)> = None;
    let mut at = 0;
    let mut body = bytes.len();
    while at < bytes.len() {
        if at > MAX_MAIL_HEADER_BYTES {
            return Err(SafetyError::limit(
                "mail-header",
                "header block bytes",
                at as u64,
                MAX_MAIL_HEADER_BYTES as u64,
            ));
        }
        let end = memchr::memchr(b'\n', &bytes[at..]).map_or(bytes.len(), |offset| at + offset);
        let line = bytes[at..end]
            .strip_suffix(b"\r")
            .unwrap_or(&bytes[at..end]);
        let next = (end + 1).min(bytes.len());
        #[cfg(test)]
        super::mbox::count_steps(next - at);
        if line.is_empty() {
            finish(&mut headers, current.take())?;
            body = next;
            break;
        }
        if matches!(line[0], b' ' | b'\t') {
            if let Some((_, value)) = current.as_mut() {
                value.push(b' ');
                value.extend_from_slice(trim(line));
                if value.len() > MAX_MAIL_FIELD_BYTES {
                    return Err(field_limit(value.len()));
                }
            } else {
                headers.malformed += 1;
            }
        } else {
            finish(&mut headers, current.take())?;
            match field_start(line) {
                Some(field) => current = Some(field),
                None => headers.malformed += 1,
            }
        }
        at = next;
        if at == bytes.len() {
            finish(&mut headers, current.take())?;
        }
    }
    if require_fields && headers.is_empty() {
        return Err(SafetyError::new(
            SafetyCode::Malformed,
            "mail-header",
            "the message has no readable header fields",
        ));
    }
    Ok((headers, body))
}

fn field_limit(observed: usize) -> SafetyError {
    SafetyError::limit(
        "mail-header",
        "header field bytes",
        observed as u64,
        MAX_MAIL_FIELD_BYTES as u64,
    )
}

fn finish(headers: &mut Headers, field: Option<(String, Vec<u8>)>) -> Result<(), SafetyError> {
    let Some(field) = field else {
        return Ok(());
    };
    if headers.fields.len() >= MAX_MAIL_HEADER_FIELDS {
        return Err(SafetyError::limit(
            "mail-header",
            "header fields",
            headers.fields.len() as u64 + 1,
            MAX_MAIL_HEADER_FIELDS as u64,
        ));
    }
    headers.fields.push(field);
    Ok(())
}

fn field_start(line: &[u8]) -> Option<(String, Vec<u8>)> {
    let colon = memchr::memchr(b':', line)?;
    let name = trim(&line[..colon]);
    if name.is_empty() || !name.iter().all(|byte| matches!(byte, 33..=126)) {
        return None;
    }
    let value = trim(&line[colon + 1..]);
    if value.len() > MAX_MAIL_FIELD_BYTES {
        return None;
    }
    Some((
        String::from_utf8_lossy(name).to_ascii_lowercase(),
        value.to_vec(),
    ))
}

fn trim(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t'))
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|byte| !matches!(byte, b' ' | b'\t'))
        .map_or(start, |last| last + 1);
    &bytes[start..end]
}

pub(super) fn clean(text: &str) -> String {
    let mut output = String::new();
    for c in text.chars() {
        match c {
            '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => {}
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                if !output.ends_with(' ') {
                    output.push(' ');
                }
            }
            c => output.push(c),
        }
    }
    output
}

fn mislabelled_utf8(word: &EncodedWord) -> bool {
    ["utf-8", "utf8", "unicode-1-1-utf-8"]
        .iter()
        .any(|name| word.label.eq_ignore_ascii_case(name))
        && std::str::from_utf8(&word.bytes).is_err()
}

fn escape_raw_words(value: &[u8]) -> Vec<u8> {
    let mut output = Vec::new();
    let mut at = 0;
    while at < value.len() {
        let word = encoded_word(&value[at..]);
        let next = at + word.as_ref().map_or(1, |word| word.length);
        let source = &value[at..next];
        at = next;
        match word.filter(|word| !source.is_ascii() && !mislabelled_utf8(word)) {
            Some(word) => {
                for piece in word.bytes.chunks(MAX_ENCODED_WORD_BYTES / 3) {
                    let payload: String = piece.iter().map(|byte| format!("={byte:02X}")).collect();
                    output.extend(format!("=?{}?Q?{payload}?=", word.label).bytes());
                }
            }
            None => output.extend_from_slice(source),
        }
    }
    output
}

fn decode_addresses(text: &str, losses: &mut Losses) -> String {
    let mut output = String::new();
    let mut parts: Vec<&str> = Vec::new();
    let mut start = 0;
    let mut at = 0;
    let mut comments = 0;
    let mut quoted = false;
    while at < text.len() {
        if let Some(word) = encoded_word(&text.as_bytes()[at..]) {
            at += word.length;
            continue;
        }
        let character = text[at..].chars().next().unwrap_or('\u{FFFD}');
        let next = at + character.len_utf8();
        let mut end = next;
        match character {
            '\\' if quoted || comments > 0 => {
                end += text[next..].chars().next().map_or(0, char::len_utf8);
            }
            '"' if comments == 0 => quoted = !quoted,
            _ if quoted => {}
            '(' => {
                if comments == 0 {
                    parts.push(&text[start..at]);
                    start = at;
                }
                comments += 1;
            }
            ')' if comments > 0 => {
                comments -= 1;
                if comments == 0 {
                    parts.push(&text[start..next]);
                    start = next;
                }
            }
            _ if comments > 0 => {}
            '<' | ':' => {
                parts.push(&text[start..at]);
                start = next;
                for part in parts.drain(..) {
                    output.push_str(&if part.starts_with('(') {
                        decode_words(part, false, losses)
                    } else {
                        decode_name(part, losses)
                    });
                }
                output.push(character);
            }
            '>' | ',' | ';' => {
                parts.push(&text[start..next]);
                start = next;
                for part in parts.drain(..) {
                    output.push_str(&decode_words(part, false, losses));
                }
            }
            _ => {}
        }
        at = end;
    }
    parts.push(&text[start..]);
    for part in parts {
        output.push_str(&decode_words(part, false, losses));
    }
    output
}

fn decode_name(part: &str, losses: &mut Losses) -> String {
    let decoded = decode_words(part, false, losses);
    if decoded == part {
        return decoded;
    }
    let name = decode_words(part, true, &mut Losses::default());
    if !name.contains(NAME_SPECIALS) {
        return decoded;
    }
    let before = &part[..part.len() - part.trim_ascii_start().len()];
    let after = &part[part.trim_ascii_end().len()..];
    let name = name.trim().replace('\\', "\\\\").replace('"', "\\\"");
    format!("{before}\"{name}\"{after}")
}

fn decode_words(text: &str, unquote: bool, losses: &mut Losses) -> String {
    let mut output = String::new();
    let mut at = 0;
    let mut quoted = false;
    let mut after_word: Option<(usize, usize)> = None;
    while at < text.len() {
        if let Some(word) = encoded_word(&text.as_bytes()[at..]) {
            if let Some((source_end, output_end)) = after_word {
                if text[source_end..at]
                    .chars()
                    .all(|c| c.is_ascii_whitespace())
                {
                    output.truncate(output_end);
                }
            }
            at += word.length;
            let mut bytes = word.bytes;
            while let Some((gap, next)) = next_word(&text[at..]).filter(|(_, next)| {
                next.label.eq_ignore_ascii_case(word.label)
                    && !charset::starts_each_word_in_ascii(word.label)
            }) {
                bytes.extend(next.bytes);
                at += gap + next.length;
            }
            let decoded = charset::decode(word.label, &bytes);
            losses.record(word.label, &decoded);
            output.push_str(&decoded.text);
            after_word = Some((at, output.len()));
            continue;
        }
        let character = text[at..].chars().next().unwrap_or('\u{FFFD}');
        at += character.len_utf8();
        if unquote && character == '"' {
            quoted = !quoted;
        } else if quoted && character == '\\' {
            let escaped = text[at..].chars().next();
            output.extend(escaped);
            at += escaped.map_or(0, char::len_utf8);
        } else {
            output.push(character);
        }
    }
    output
}

struct EncodedWord<'a> {
    label: &'a str,
    bytes: Vec<u8>,
    length: usize,
}

fn next_word(text: &str) -> Option<(usize, EncodedWord<'_>)> {
    let rest = text.trim_ascii_start();
    Some((text.len() - rest.len(), encoded_word(rest.as_bytes())?))
}

fn find_within(haystack: &[u8], needle: &[u8], limit: usize) -> Option<usize> {
    haystack
        .windows(needle.len())
        .take(limit)
        .position(|window| window == needle)
}

fn encoded_word(text: &[u8]) -> Option<EncodedWord<'_>> {
    let rest = text.strip_prefix(b"=?")?;
    let token_end = rest
        .iter()
        .take(MAX_ENCODED_WORD_BYTES + MAX_CHARSET_LABEL_BYTES + 8)
        .position(u8::is_ascii_whitespace)
        .unwrap_or_else(|| {
            rest.len()
                .min(MAX_ENCODED_WORD_BYTES + MAX_CHARSET_LABEL_BYTES + 8)
        });
    let token = &rest[..token_end];
    let charset_end = find_within(token, b"?", MAX_CHARSET_LABEL_BYTES)?;
    let label = std::str::from_utf8(&token[..charset_end])
        .ok()?
        .split('*')
        .next()?;
    let after_charset = &token[charset_end + 1..];
    let encoding = after_charset.first()?.to_ascii_lowercase();
    if after_charset.get(1) != Some(&b'?') || label.is_empty() {
        return None;
    }
    let payload_start = &after_charset[2..];
    let payload_end = find_within(payload_start, b"?=", MAX_ENCODED_WORD_BYTES + 1)?;
    let payload = &payload_start[..payload_end];
    if payload.contains(&b'?') {
        return None;
    }
    let bytes = match encoding {
        b'b' => transfer::base64_decode(payload, MAX_ENCODED_WORD_BYTES)?,
        b'q' => transfer::q_decode(payload),
        _ => return None,
    };
    Some(EncodedWord {
        label,
        bytes,
        length: 2 + charset_end + 1 + 2 + payload_end + 2,
    })
}

pub(super) struct Structured {
    pub value: String,
    params: Vec<Parameter>,
}

pub(super) struct Parameter {
    name: String,
    pub value: String,
    pub losses: Losses,
    extended: bool,
    complete: bool,
}

impl Structured {
    pub(super) fn parse(text: &str, assumed: bool) -> Self {
        let mut pieces = split_unquoted(text).into_iter();
        let value = pieces.next().unwrap_or_default().trim().to_owned();
        let mut raw: Vec<(String, String)> = Vec::new();
        for piece in pieces.take(MAX_PARAMETERS * 2) {
            if let Some((name, value)) = piece.split_once('=') {
                let name = name.trim().to_ascii_lowercase();
                if !name.is_empty() {
                    raw.push((name, unquote(value.trim())));
                }
            }
        }
        Self {
            value,
            params: merge_parameters(raw, assumed),
        }
    }

    pub(super) fn param(&self, name: &str) -> Option<&str> {
        self.parameter(name)
            .map(|parameter| parameter.value.as_str())
    }

    pub(super) fn parameter(&self, name: &str) -> Option<&Parameter> {
        self.params
            .iter()
            .filter(|parameter| parameter.name == name)
            .min_by_key(|parameter| {
                let unread = !parameter.complete
                    || parameter.value.trim().is_empty()
                    || !parameter.losses.unsupported.is_empty();
                (unread, !parameter.extended)
            })
    }
}

fn split_unquoted(text: &str) -> Vec<String> {
    let mut pieces = vec![String::new()];
    let mut quoted = false;
    let mut escaped = false;
    for c in text.chars() {
        let current = pieces.last_mut().expect("one piece always exists");
        if escaped {
            current.push(c);
            escaped = false;
        } else if quoted && c == '\\' {
            current.push(c);
            escaped = true;
        } else if c == '"' {
            quoted = !quoted;
            current.push(c);
        } else if c == ';' && !quoted {
            pieces.push(String::new());
        } else {
            current.push(c);
        }
    }
    pieces
}

fn unquote(value: &str) -> String {
    let Some(inner) = value.strip_prefix('"') else {
        return value.to_owned();
    };
    let mut output = String::new();
    let mut escaped = false;
    for c in inner.chars() {
        if escaped {
            output.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            break;
        } else {
            output.push(c);
        }
    }
    output
}

fn merge_parameters(raw: Vec<(String, String)>, assumed: bool) -> Vec<Parameter> {
    let mut merged = Vec::new();
    let mut extended: Vec<(String, usize, bool, String)> = Vec::new();
    for (name, value) in raw {
        match split_extended(&name) {
            Some((base, index, encoded)) if extended.len() < MAX_PARAMETER_PIECES => {
                extended.push((base, index, encoded, value));
            }
            Some(_) => {}
            None => {
                let mut losses = Losses::default();
                if assumed {
                    losses.guess(&value);
                }
                let value = clean(&decode_words(&value, false, &mut losses));
                merged.push(Parameter {
                    name,
                    value,
                    losses,
                    extended: false,
                    complete: true,
                });
            }
        }
    }
    let mut bases: Vec<String> = extended.iter().map(|piece| piece.0.clone()).collect();
    bases.sort();
    bases.dedup();
    for base in bases {
        let mut pieces: Vec<_> = extended.iter().filter(|piece| piece.0 == base).collect();
        pieces.sort_by_key(|piece| piece.1);
        let mut label = String::from("utf-8");
        let mut bytes = Vec::new();
        let mut losses = Losses::default();
        for (position, (_, _, encoded, value)) in pieces.iter().enumerate() {
            let mut text = value.as_str();
            if assumed {
                losses.guess(text);
            }
            if position == 0 && *encoded {
                let mut parts = text.splitn(3, '\'');
                if let (Some(found), Some(_), Some(rest)) =
                    (parts.next(), parts.next(), parts.next())
                {
                    if !found.is_empty() {
                        label = found.to_owned();
                    }
                    text = rest;
                }
            }
            if *encoded {
                bytes.extend(percent_decode(text));
            } else {
                bytes.extend_from_slice(text.as_bytes());
            }
        }
        let decoded = charset::decode(&label, &bytes);
        losses.record(&label, &decoded);
        merged.push(Parameter {
            name: base,
            value: clean(&decoded.text),
            losses,
            extended: true,
            complete: pieces.iter().enumerate().all(|(at, piece)| piece.1 == at),
        });
    }
    merged
}

fn split_extended(name: &str) -> Option<(String, usize, bool)> {
    let (rest, encoded) = match name.strip_suffix('*') {
        Some(rest) => (rest, true),
        None => (name, false),
    };
    if let Some((base, index)) = rest.rsplit_once('*') {
        if let Ok(index) = index.parse::<usize>() {
            return Some((base.to_owned(), index, encoded));
        }
    }
    encoded.then(|| (rest.to_owned(), 0, true))
}

fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut output = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let decoded = (bytes[at] == b'%')
            .then(|| hex_byte(bytes, at + 1))
            .flatten();
        match decoded {
            Some(byte) => {
                output.push(byte);
                at += 3;
            }
            None => {
                output.push(bytes[at]);
                at += 1;
            }
        }
    }
    output
}

fn hex_byte(bytes: &[u8], at: usize) -> Option<u8> {
    let digit = |byte: u8| char::from(byte).to_digit(16);
    let high = digit(*bytes.get(at)?)?;
    let low = digit(*bytes.get(at + 1)?)?;
    u8::try_from(high << 4 | low).ok()
}
