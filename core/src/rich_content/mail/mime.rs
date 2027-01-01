use crate::document_security::{SafetyCode, SafetyError};

use super::super::MAX_HTML_IMAGE_BYTES;
use super::charset::{self, Losses};
use super::header::{self, Headers, Structured};
use super::transfer;
use super::{
    Control, MAX_MAIL_DECODED_BYTES, MAX_MAIL_MIME_DEPTH, MAX_MAIL_PARTS, MAX_MAIL_TEXT_PART_BYTES,
};

const MAX_BOUNDARY_BYTES: usize = 200;

pub(super) struct Text {
    pub html: bool,
    pub charset: Option<String>,
    pub bytes: Vec<u8>,
}

impl Text {
    fn is_blank(&self) -> bool {
        let decoded = match &self.charset {
            Some(label) => charset::decode(label, &self.bytes),
            None => charset::decode_undeclared(&self.bytes).0,
        };
        decoded.text.chars().all(|character| {
            character.is_whitespace()
                || matches!(
                    character,
                    '\u{AD}' | '\u{34F}' | '\u{200B}'..='\u{200D}' | '\u{2060}' | '\u{FEFF}'
                )
        })
    }
}

pub(super) struct Attachment {
    pub name: Option<String>,
    pub media_type: String,
    pub size: u64,
}

pub(super) struct Inline {
    pub cid: Option<String>,
    pub media_type: String,
    pub bytes: Option<Vec<u8>>,
}

#[derive(Default)]
pub(super) struct Collected {
    pub texts: Vec<Text>,
    pub hidden: Vec<Text>,
    pub attachments: Vec<Attachment>,
    pub inlines: Vec<Inline>,
    pub signed: bool,
    pub malformed: usize,
    pub unknown_encodings: usize,
    pub unclosed: usize,
    pub losses: Losses,
}

impl Collected {
    fn absorb(&mut self, other: Collected) {
        self.texts.extend(other.texts);
        self.hidden.extend(other.hidden);
        self.attachments.extend(other.attachments);
        self.inlines.extend(other.inlines);
        self.signed |= other.signed;
        self.losses.merge(other.losses);
    }

    fn has_plain(&self) -> bool {
        self.texts.iter().any(|text| !text.html && !text.is_blank())
    }

    fn has_html(&self) -> bool {
        self.texts.iter().any(|text| text.html)
    }
}

pub(super) struct Walk<'a> {
    control: &'a Control<'a>,
    parts: usize,
    decoded: usize,
    malformed: usize,
    unknown_encodings: usize,
    unclosed: usize,
    declared: Option<String>,
}

impl<'a> Walk<'a> {
    pub(super) fn new(control: &'a Control<'a>) -> Self {
        Self {
            control,
            parts: 0,
            decoded: 0,
            malformed: 0,
            unknown_encodings: 0,
            unclosed: 0,
            declared: None,
        }
    }

    pub(super) fn message(&mut self, bytes: &[u8]) -> Result<(Headers, Collected), SafetyError> {
        let (mut headers, mut collected) = self.whole(bytes)?;
        let declared = collected.texts.iter().find_map(|text| text.charset.clone());
        if collected.losses.assumed && declared.is_some() {
            *self = Self {
                declared: declared.clone(),
                ..Self::new(self.control)
            };
            (headers, collected) = self.whole(bytes)?;
        }
        headers.declared = declared;
        Ok((headers, collected))
    }

    fn whole(&mut self, bytes: &[u8]) -> Result<(Headers, Collected), SafetyError> {
        let (mut headers, body) = header::parse(bytes, true)?;
        headers.declared.clone_from(&self.declared);
        self.malformed += headers.malformed;
        let mut collected = self.entity(&headers, &bytes[body..], 0, "text/plain")?;
        collected.malformed = self.malformed;
        collected.unknown_encodings = self.unknown_encodings;
        collected.unclosed = self.unclosed;
        Ok((headers, collected))
    }

    fn part(
        &mut self,
        bytes: &[u8],
        depth: usize,
        default: &str,
    ) -> Result<Collected, SafetyError> {
        let (mut headers, body) = header::parse(bytes, false)?;
        headers.declared.clone_from(&self.declared);
        self.malformed += headers.malformed;
        self.entity(&headers, &bytes[body..], depth, default)
    }

    fn entity(
        &mut self,
        headers: &Headers,
        body: &[u8],
        depth: usize,
        default: &str,
    ) -> Result<Collected, SafetyError> {
        self.control.checkpoint()?;
        self.parts += 1;
        if self.parts > MAX_MAIL_PARTS {
            return Err(SafetyError::limit(
                "mail-mime",
                "MIME parts",
                self.parts as u64,
                MAX_MAIL_PARTS as u64,
            ));
        }
        if depth > MAX_MAIL_MIME_DEPTH {
            return Err(SafetyError::limit(
                "mail-mime",
                "MIME nesting depth",
                depth as u64,
                MAX_MAIL_MIME_DEPTH as u64,
            ));
        }
        let content_type = headers
            .structured("content-type")
            .unwrap_or_else(|| Structured::parse(default, false));
        let media_type = normalized_type(&content_type.value, default);
        let disposition = headers.structured("content-disposition");
        let disposition_value = disposition
            .as_ref()
            .map(|d| d.value.to_ascii_lowercase())
            .unwrap_or_default();
        let name = disposition
            .as_ref()
            .and_then(|d| d.parameter("filename"))
            .or_else(|| content_type.parameter("name"))
            .map(|name| (header::clean(&name.value), name.losses.clone()))
            .filter(|(name, _)| !name.trim().is_empty());
        let encoding = headers
            .raw("content-transfer-encoding")
            .map(|value| {
                let value = String::from_utf8_lossy(value).trim().to_ascii_lowercase();
                value
                    .split([' ', '\t', '(', ';'])
                    .next()
                    .unwrap_or_default()
                    .to_owned()
            })
            .unwrap_or_default();
        let (kind, subtype) = media_type.split_once('/').unwrap_or(("text", "plain"));
        if kind == "multipart" {
            return self.multipart(subtype, &content_type, body, depth);
        }
        let attachment_disposition = disposition_value == "attachment";
        match (kind, subtype) {
            ("application", "pkcs7-mime" | "x-pkcs7-mime") => {
                let smime = content_type
                    .param("smime-type")
                    .map(str::to_ascii_lowercase);
                if matches!(smime.as_deref(), None | Some("enveloped-data")) {
                    return Err(encrypted("S/MIME (application/pkcs7-mime enveloped data)"));
                }
                Ok(self.attachment(name, media_type, body, &encoding))
            }
            ("text", "plain" | "html")
                if !attachment_disposition
                    && (name.is_none()
                        || disposition_value == "inline"
                        || depth == 0 && disposition.is_none())
                    && transfer::decoded_len(body, &encoding).is_some() =>
            {
                self.unknown_encodings += usize::from(!transfer::is_known(&encoding));
                self.text(subtype == "html", &content_type, body, &encoding)
            }
            ("image", _) if !attachment_disposition => {
                let cid = headers
                    .text("content-id", &mut Losses::default())
                    .map(|id| id.trim().trim_matches(['<', '>']).to_ascii_lowercase());
                if disposition_value == "inline" || cid.is_some() {
                    self.inline(cid.filter(|id| !id.is_empty()), media_type, body, &encoding)
                } else {
                    Ok(self.attachment(name, media_type, body, &encoding))
                }
            }
            _ => Ok(self.attachment(name, media_type, body, &encoding)),
        }
    }

    fn charge(&mut self, bytes: usize) -> Result<(), SafetyError> {
        self.decoded = self.decoded.saturating_add(bytes);
        if self.decoded > MAX_MAIL_DECODED_BYTES {
            return Err(SafetyError::limit(
                "mail-body",
                "decoded body bytes",
                self.decoded as u64,
                MAX_MAIL_DECODED_BYTES as u64,
            ));
        }
        Ok(())
    }

    fn decode(
        &mut self,
        body: &[u8],
        encoding: &str,
        limit: usize,
    ) -> Result<Vec<u8>, SafetyError> {
        let decoded = transfer::decode(body, encoding, limit).ok_or_else(|| {
            SafetyError::limit(
                "mail-body",
                "decoded part bytes",
                transfer::decoded_len(body, encoding).unwrap_or_default(),
                limit as u64,
            )
        })?;
        self.charge(decoded.len())?;
        Ok(decoded)
    }

    fn text(
        &mut self,
        html: bool,
        content_type: &Structured,
        body: &[u8],
        encoding: &str,
    ) -> Result<Collected, SafetyError> {
        let bytes = self.decode(body, encoding, MAX_MAIL_TEXT_PART_BYTES)?;
        Ok(Collected {
            texts: vec![Text {
                html,
                charset: content_type
                    .param("charset")
                    .and_then(|label| label.trim_start().split([' ', '\t', '(']).next())
                    .filter(|label| html || bytes.is_ascii() || !charset::names_ascii(label))
                    .map(str::to_owned),
                bytes,
            }],
            ..Collected::default()
        })
    }

    fn inline(
        &mut self,
        cid: Option<String>,
        media_type: String,
        body: &[u8],
        encoding: &str,
    ) -> Result<Collected, SafetyError> {
        let embeddable = cid.is_some()
            && encoding == "base64"
            && matches!(
                media_type.as_str(),
                "image/png" | "image/jpeg" | "image/jpg"
            );
        let bytes = if embeddable {
            match transfer::base64_decode(body, MAX_HTML_IMAGE_BYTES) {
                Some(bytes) => {
                    self.charge(bytes.len())?;
                    Some(bytes)
                }
                None => None,
            }
        } else {
            None
        };
        Ok(Collected {
            inlines: vec![Inline {
                cid,
                media_type,
                bytes,
            }],
            ..Collected::default()
        })
    }

    fn attachment(
        &mut self,
        name: Option<(String, Losses)>,
        media_type: String,
        body: &[u8],
        encoding: &str,
    ) -> Collected {
        let (name, losses) = name.unzip();
        let size = transfer::decoded_len(body, encoding).unwrap_or(body.len() as u64);
        Collected {
            attachments: vec![Attachment {
                name,
                media_type,
                size,
            }],
            losses: losses.unwrap_or_default(),
            ..Collected::default()
        }
    }

    fn multipart(
        &mut self,
        subtype: &str,
        content_type: &Structured,
        body: &[u8],
        depth: usize,
    ) -> Result<Collected, SafetyError> {
        if subtype == "encrypted" {
            return Err(encrypted("PGP/MIME (multipart/encrypted)"));
        }
        let boundary = content_type
            .param("boundary")
            .filter(|boundary| !boundary.is_empty() && boundary.len() <= MAX_BOUNDARY_BYTES)
            .ok_or_else(|| {
                SafetyError::new(
                    SafetyCode::Malformed,
                    "mail-mime",
                    "a multipart body has no usable boundary parameter",
                )
            })?;
        let (parts, closed) = split_parts(
            body,
            boundary.as_bytes(),
            MAX_MAIL_PARTS - self.parts.min(MAX_MAIL_PARTS),
        )?;
        if parts.is_empty() {
            return Err(SafetyError::new(
                SafetyCode::Malformed,
                "mail-mime",
                "the multipart boundary does not occur in the body",
            ));
        }
        self.unclosed += usize::from(!closed);
        let default = if subtype == "digest" {
            "message/rfc822"
        } else {
            "text/plain"
        };
        match subtype {
            "signed" => {
                let mut collected = self.part(parts[0], depth + 1, default)?;
                collected.signed = true;
                Ok(collected)
            }
            "alternative" => {
                let mut children = Vec::new();
                for part in parts {
                    children.push(self.part(part, depth + 1, default)?);
                }
                let chosen = children
                    .iter()
                    .position(Collected::has_plain)
                    .or_else(|| children.iter().position(Collected::has_html))
                    .unwrap_or(0);
                let mut collected = Collected::default();
                for (index, mut child) in children.into_iter().enumerate() {
                    if index != chosen {
                        child.hidden.append(&mut child.texts);
                    }
                    collected.absorb(child);
                }
                Ok(collected)
            }
            _ => {
                let mut collected = Collected::default();
                for part in parts {
                    collected.absorb(self.part(part, depth + 1, default)?);
                }
                Ok(collected)
            }
        }
    }
}

pub(super) fn encrypted(name: &str) -> SafetyError {
    SafetyError::new(
        SafetyCode::Encrypted,
        "mail-mime",
        format!("{name} messages are encrypted and are not read"),
    )
}

fn normalized_type(value: &str, default: &str) -> String {
    let lowered = value
        .trim()
        .split([' ', '\t', '('])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match lowered.split_once('/') {
        Some((kind, subtype))
            if !kind.is_empty()
                && !subtype.is_empty()
                && lowered.bytes().all(|byte| byte.is_ascii_graphic()) =>
        {
            lowered
        }
        _ => default.to_owned(),
    }
}

fn split_parts<'a>(
    body: &'a [u8],
    boundary: &[u8],
    limit: usize,
) -> Result<(Vec<&'a [u8]>, bool), SafetyError> {
    let mut parts: Vec<&[u8]> = Vec::new();
    let mut part_start: Option<usize> = None;
    let mut at = 0;
    while at < body.len() {
        let end = memchr::memchr(b'\n', &body[at..]).map_or(body.len(), |offset| at + offset);
        let line = body[at..end].strip_suffix(b"\r").unwrap_or(&body[at..end]);
        let next = (end + 1).min(body.len());
        let delimiter = delimiter(line, boundary);
        if let Some(closing) = delimiter {
            if let Some(start) = part_start.take() {
                parts.push(trim_final_break(&body[start..at]));
                if parts.len() > limit {
                    return Err(SafetyError::limit(
                        "mail-mime",
                        "MIME parts",
                        parts.len() as u64,
                        MAX_MAIL_PARTS as u64,
                    ));
                }
            }
            if closing {
                return Ok((parts, true));
            }
            part_start = Some(next);
        }
        at = next;
    }
    if let Some(start) = part_start {
        parts.push(&body[start.min(body.len())..]);
    }
    Ok((parts, false))
}

fn delimiter(line: &[u8], boundary: &[u8]) -> Option<bool> {
    let rest = line.strip_prefix(b"--")?.strip_prefix(boundary)?;
    if let Some(after) = rest.strip_prefix(b"--") {
        return after
            .iter()
            .all(|byte| matches!(byte, b' ' | b'\t'))
            .then_some(true);
    }
    rest.iter()
        .all(|byte| matches!(byte, b' ' | b'\t'))
        .then_some(false)
}

fn trim_final_break(part: &[u8]) -> &[u8] {
    let part = part.strip_suffix(b"\n").unwrap_or(part);
    part.strip_suffix(b"\r").unwrap_or(part)
}
