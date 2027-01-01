use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

use crate::document_security::{SafetyCode, SafetyError};
use crate::read::guard::human_bytes;

use super::super::bidi::first_strong_direction;
use super::super::html::read_html_bytes;
use super::super::plain_text_read::document_from_text;
use super::super::reasons::MailReason;
use super::super::table_copies::block_bytes;
use super::super::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticSeverity, Document,
    DocumentBlock, DocumentSection, EmbeddedMedia, FidelityImpact, HeadingLevel, ListItem, MediaId,
    Metadata, Paragraph, ParagraphStyle, ReasonParam, Run, TextStyle, MAX_HTML_IMAGES_TOTAL_BYTES,
};
use super::charset::{self, Losses};
use super::header::{self, Headers};
use super::mime::{encrypted, Collected, Inline, Text};
use super::pgp;
use super::transfer::base64_encode;
use super::{Control, MAX_MAIL_ATTACHMENTS_LISTED, MAX_MAIL_DECODED_BYTES};

const HEADER_FIELDS: [(&str, &str); 4] = [
    ("From", "from"),
    ("To", "to"),
    ("Cc", "cc"),
    ("Date", "date"),
];
const NO_SUBJECT: &str = "(no subject)";
const MAX_CONTENT_ID_BYTES: usize = 256;

#[derive(Default)]
struct Findings {
    attachments: usize,
    inline_images: usize,
    signed: usize,
    unreadable: usize,
    malformed: usize,
    unknown_encodings: usize,
    unclosed: usize,
    losses: Losses,
}

impl Findings {
    fn merge(&mut self, other: Findings) {
        self.attachments += other.attachments;
        self.inline_images += other.inline_images;
        self.signed += other.signed;
        self.unreadable += other.unreadable;
        self.malformed += other.malformed;
        self.unknown_encodings += other.unknown_encodings;
        self.unclosed += other.unclosed;
        self.losses.merge(other.losses);
    }
}

type ImageIndex = HashMap<String, usize>;

#[derive(Default)]
pub(super) struct Rendered {
    images: Option<ImageIndex>,
    blocks: Vec<DocumentBlock>,
    media: BTreeMap<MediaId, EmbeddedMedia>,
    diagnostics: Vec<Diagnostic>,
    findings: Findings,
    text_bytes: usize,
    embedded_bytes: usize,
    subject: Option<String>,
    from: Option<String>,
}

#[derive(Default)]
pub(super) struct Builder {
    blocks: Vec<DocumentBlock>,
    media: BTreeMap<MediaId, EmbeddedMedia>,
    diagnostics: Vec<Diagnostic>,
    findings: Findings,
    text_bytes: usize,
    embedded_bytes: usize,
    subject: Option<String>,
    from: Option<String>,
    rendered: usize,
}

fn run(text: impl Into<String>, bold: bool) -> Run {
    Run {
        text: text.into(),
        style: TextStyle {
            bold,
            ..TextStyle::default()
        },
        ..Run::default()
    }
}

fn paragraph(runs: Vec<Run>) -> Paragraph {
    Paragraph {
        runs,
        ..Paragraph::default()
    }
}

fn heading(text: &str, level: HeadingLevel) -> DocumentBlock {
    DocumentBlock::Paragraph(Paragraph {
        style: ParagraphStyle {
            heading: Some(level),
            direction: first_strong_direction(text),
            ..ParagraphStyle::default()
        },
        runs: vec![run(text, false)],
        list: None,
        continues_item: None,
    })
}

fn list_item(text: &str) -> DocumentBlock {
    DocumentBlock::Paragraph(Paragraph {
        style: ParagraphStyle {
            direction: first_strong_direction(text),
            ..ParagraphStyle::default()
        },
        runs: vec![run(text, false)],
        list: Some(ListItem {
            level: 0,
            number: None,
            marker: "•".to_owned(),
        }),
        continues_item: None,
    })
}

fn heading_text(position: Option<(usize, usize)>, subject: &str) -> String {
    match position {
        Some((number, total)) => format!("Message {number} of {total}: {subject}"),
        None => subject.to_owned(),
    }
}

fn header_paragraph(headers: &Headers, losses: &mut Losses) -> Option<DocumentBlock> {
    let mut runs = Vec::new();
    for (label, name) in HEADER_FIELDS {
        let value = match name {
            "to" | "cc" => headers.addresses(name, losses),
            _ => headers.text(name, losses).unwrap_or_default(),
        };
        if value.trim().is_empty() {
            continue;
        }
        if !runs.is_empty() {
            runs.push(run("\n", false));
        }
        runs.push(run(format!("{label}:"), true));
        runs.push(run(format!(" {}", value.trim()), false));
    }
    (!runs.is_empty()).then(|| DocumentBlock::Paragraph(paragraph(runs)))
}

pub(super) fn render(
    position: Option<(usize, usize)>,
    headers: &Headers,
    collected: Collected,
    control: &Control,
) -> Result<Rendered, SafetyError> {
    for text in collected.hidden.iter().filter(|text| pgp::is_named(text)) {
        control.checkpoint()?;
        match Rendered::default().text(0, 0, text, &[], control) {
            Err(error) if error.code() == SafetyCode::Encrypted => return Err(error),
            _ => {}
        }
    }
    let mut losses = collected.losses.clone();
    let subject = headers
        .text("subject", &mut losses)
        .map(|subject| subject.trim().to_owned())
        .filter(|subject| !subject.is_empty());
    let from = headers
        .text("from", &mut Losses::default())
        .map(|from| from.trim().to_owned())
        .filter(|from| !from.is_empty());
    let mut rendered = Rendered {
        blocks: vec![heading(
            &heading_text(position, subject.as_deref().unwrap_or(NO_SUBJECT)),
            HeadingLevel::Level1,
        )],
        findings: Findings {
            malformed: collected.malformed,
            unknown_encodings: collected.unknown_encodings,
            unclosed: collected.unclosed,
            signed: usize::from(collected.signed),
            attachments: collected.attachments.len(),
            inline_images: collected.inlines.len(),
            losses,
            ..Findings::default()
        },
        subject,
        from,
        ..Rendered::default()
    };
    let fields = header_paragraph(headers, &mut rendered.findings.losses);
    rendered.blocks.extend(fields);
    let number = position.map_or(1, |(number, _)| number);
    for (index, text) in collected.texts.iter().enumerate() {
        control.checkpoint()?;
        rendered.text_bytes += text.bytes.len();
        rendered.text(number, index, text, &collected.inlines, control)?;
    }
    rendered.attachments(&collected);
    Ok(rendered)
}

impl Rendered {
    fn decode(&mut self, text: &Text, bytes: &[u8]) -> String {
        match text.charset.as_deref() {
            Some(label) => {
                let decoded = charset::decode(label, bytes);
                self.findings.losses.record(label, &decoded);
                decoded.text
            }
            None => {
                let (decoded, assumed) = charset::decode_undeclared(bytes);
                if assumed {
                    self.findings.losses.guess(&decoded.text);
                }
                decoded.text
            }
        }
    }

    fn text(
        &mut self,
        number: usize,
        index: usize,
        text: &Text,
        inlines: &[Inline],
        control: &Control,
    ) -> Result<(), SafetyError> {
        let start = self.blocks.len();
        if text.html {
            self.html(number, index, text, inlines, control)?;
        } else {
            self.plain(text, control)?;
        }
        if pgp::shows_message(&self.blocks[start..]) {
            return Err(encrypted("OpenPGP (inline PGP MESSAGE)"));
        }
        Ok(())
    }

    fn plain(&mut self, text: &Text, control: &Control) -> Result<(), SafetyError> {
        let decoded = self.decode(text, &text.bytes);
        let document = document_from_text(&decoded, |bytes| control.charge(bytes))?;
        self.diagnostics.extend(document.diagnostics);
        for section in document.sections {
            self.blocks.extend(section.blocks);
        }
        Ok(())
    }

    fn html(
        &mut self,
        number: usize,
        index: usize,
        text: &Text,
        inlines: &[Inline],
        control: &Control,
    ) -> Result<(), SafetyError> {
        let embedded = embed_images(
            &text.bytes,
            inlines,
            self.images.get_or_insert_with(|| image_index(inlines)),
            &mut self.embedded_bytes,
            control,
        )?;
        let input: Cow<[u8]> = match text.charset.as_deref() {
            Some(_) => {
                let decoded = self.decode(text, &embedded);
                let mut bytes = vec![0xEF, 0xBB, 0xBF];
                bytes.extend_from_slice(decoded.as_bytes());
                Cow::Owned(bytes)
            }
            None => embedded,
        };
        let report = read_html_bytes(&input, &|| control.cancelled()).map_err(html_error)?;
        let prefix = format!("mail{number}-{index}-");
        let document = report.document;
        let blocks = document.sections.iter().flat_map(|section| &section.blocks);
        let media = document
            .media
            .values()
            .map(|media| media.bytes.len() as u64);
        control.charge(blocks.map(block_bytes).chain(media).sum())?;
        self.media.extend(
            document
                .media
                .into_iter()
                .map(|(id, media)| (MediaId(format!("{prefix}{}", id.0)), media)),
        );
        self.diagnostics.extend(document.diagnostics);
        for section in document.sections {
            for mut block in section.blocks {
                if let DocumentBlock::Image(image) = &mut block {
                    image.media = MediaId(format!("{prefix}{}", image.media.0));
                }
                self.blocks.push(block);
            }
        }
        Ok(())
    }

    fn attachments(&mut self, collected: &Collected) {
        let count = collected.attachments.len();
        if count > 0 {
            self.blocks.push(heading(
                &format!("Attachments ({count})"),
                HeadingLevel::Level2,
            ));
            for attachment in collected
                .attachments
                .iter()
                .take(MAX_MAIL_ATTACHMENTS_LISTED)
            {
                let name = attachment.name.as_deref().unwrap_or("(unnamed)");
                self.blocks.push(list_item(&format!(
                    "{name} — {} — {}",
                    attachment.media_type,
                    human_bytes(attachment.size)
                )));
            }
            if count > MAX_MAIL_ATTACHMENTS_LISTED {
                self.blocks
                    .push(DocumentBlock::Paragraph(paragraph(vec![run(
                        format!(
                            "…and {} more attachments are not listed.",
                            count - MAX_MAIL_ATTACHMENTS_LISTED
                        ),
                        false,
                    )])));
            }
        }
        if !collected.inlines.is_empty() {
            self.blocks
                .push(DocumentBlock::Paragraph(paragraph(vec![run(
                    format!("Inline images: {}", collected.inlines.len()),
                    false,
                )])));
        }
    }
}

fn html_error(error: super::super::HtmlReadError) -> SafetyError {
    use super::super::HtmlReadError;
    match error {
        HtmlReadError::Cancelled => SafetyError::new(
            SafetyCode::Cancelled,
            "mail-html",
            "mail reading was cancelled",
        ),
        HtmlReadError::InputTooLarge { actual, limit } => {
            SafetyError::limit("mail-html", "HTML part bytes", actual as u64, limit as u64)
        }
        HtmlReadError::LimitExceeded { resource, limit } => {
            SafetyError::limit("mail-html", resource, limit as u64 + 1, limit as u64)
        }
        HtmlReadError::UnsupportedEncoding { label } => SafetyError::new(
            SafetyCode::UnsupportedContent,
            "mail-html",
            format!(
                "the HTML part declares the unsupported {} encoding",
                header::clean(&label)
            ),
        ),
        HtmlReadError::InvalidDocument(error) => SafetyError::new(
            SafetyCode::Malformed,
            "mail-html",
            format!("the HTML part does not form a valid document: {error:?}"),
        ),
    }
}

#[cfg(test)]
thread_local! {
    static EMBED_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn image_index(inlines: &[Inline]) -> ImageIndex {
    #[cfg(test)]
    EMBED_STEPS.set(EMBED_STEPS.get() + inlines.len());
    inlines
        .iter()
        .enumerate()
        .filter(|(_, inline)| inline.bytes.is_some())
        .filter_map(|(at, inline)| Some((inline.cid.clone()?, at)))
        .collect()
}

fn data_uri(prefix: &str, bytes: &[u8]) -> String {
    #[cfg(test)]
    EMBED_STEPS.set(EMBED_STEPS.get() + bytes.len());
    format!("{prefix}{}", base64_encode(bytes))
}

fn embed_images<'a>(
    html: &'a [u8],
    inlines: &[Inline],
    index: &ImageIndex,
    spent: &mut usize,
    control: &Control,
) -> Result<Cow<'a, [u8]>, SafetyError> {
    if index.is_empty() {
        return Ok(Cow::Borrowed(html));
    }
    let mut uris: HashMap<usize, String> = HashMap::new();
    let mut output: Vec<u8> = Vec::new();
    let mut matches = 0usize;
    let mut at = 0;
    while at < html.len() {
        let reference = html[at..]
            .get(..4)
            .filter(|head| head.eq_ignore_ascii_case(b"cid:"))
            .filter(|_| at > 0 && matches!(html[at - 1], b'"' | b'\'' | b'='))
            .and_then(|_| {
                let rest = &html[at + 4..];
                let end = rest
                    .iter()
                    .take(MAX_CONTENT_ID_BYTES + 1)
                    .position(|byte| {
                        matches!(
                            byte,
                            b'"' | b'\'' | b'<' | b'>' | b')' | b' ' | b'\t' | b'\r' | b'\n'
                        )
                    })
                    .or_else(|| (rest.len() <= MAX_CONTENT_ID_BYTES).then_some(rest.len()))?;
                let wanted = String::from_utf8_lossy(&rest[..end]).to_ascii_lowercase();
                Some((*index.get(wanted.as_str())?, end))
            });
        let Some((image, end)) = reference else {
            output.push(html[at]);
            at += 1;
            continue;
        };
        matches += 1;
        if matches.is_multiple_of(256) {
            control.checkpoint()?;
        }
        let prefix = if inlines[image].media_type == "image/png" {
            "data:image/png;base64,"
        } else {
            "data:image/jpeg;base64,"
        };
        let bytes = inlines[image].bytes.as_deref().unwrap_or_default();
        let length = prefix.len() + bytes.len().div_ceil(3) * 4;
        if *spent + length > MAX_HTML_IMAGES_TOTAL_BYTES {
            output.push(html[at]);
            at += 1;
            continue;
        }
        let uri = uris.entry(image).or_insert_with(|| data_uri(prefix, bytes));
        output.extend_from_slice(uri.as_bytes());
        *spent += length;
        at += 4 + end;
    }
    Ok(Cow::Owned(output))
}

impl Builder {
    pub(super) fn commit(&mut self, rendered: Rendered) -> Result<(), SafetyError> {
        self.text_bytes += rendered.text_bytes;
        if self.text_bytes > MAX_MAIL_DECODED_BYTES {
            return Err(SafetyError::limit(
                "mail-body",
                "decoded body bytes",
                self.text_bytes as u64,
                MAX_MAIL_DECODED_BYTES as u64,
            ));
        }
        self.embedded_bytes += rendered.embedded_bytes;
        if self.embedded_bytes > MAX_MAIL_DECODED_BYTES {
            return Err(SafetyError::limit(
                "mail-body",
                "embedded image bytes",
                self.embedded_bytes as u64,
                MAX_MAIL_DECODED_BYTES as u64,
            ));
        }
        if self.rendered > 0 {
            self.blocks.push(DocumentBlock::PageBreak);
        }
        if self.rendered == 0 {
            self.subject = rendered.subject;
            self.from = rendered.from;
        }
        self.rendered += 1;
        self.blocks.extend(rendered.blocks);
        self.media.extend(rendered.media);
        self.diagnostics.extend(rendered.diagnostics);
        self.findings.merge(rendered.findings);
        Ok(())
    }

    pub(super) fn unreadable(&mut self, number: usize, total: usize, error: &SafetyError) {
        if self.rendered > 0 {
            self.blocks.push(DocumentBlock::PageBreak);
        }
        self.rendered += 1;
        self.blocks.push(heading(
            &format!("Message {number} of {total}"),
            HeadingLevel::Level1,
        ));
        let reason = match error.target_value() {
            Some(target) => format!("{target}: {}", error.detail()),
            None => error.detail().to_owned(),
        };
        self.blocks
            .push(DocumentBlock::Paragraph(paragraph(vec![run(
                format!(
                    "This message could not be read ({}): {reason}.",
                    error.code().as_str()
                ),
                false,
            )])));
        self.findings.unreadable += 1;
    }

    pub(super) fn finish(self, single: bool) -> Result<Document, SafetyError> {
        let metadata = Metadata {
            title: single.then(|| self.subject.clone()).flatten(),
            authors: single
                .then(|| self.from.clone())
                .flatten()
                .into_iter()
                .collect(),
            ..Metadata::default()
        };
        let mut diagnostics = self.diagnostics;
        diagnostics.extend(self.findings.into_diagnostics());
        let document = Document {
            metadata,
            media: self.media,
            header_footers: Default::default(),
            sections: vec![DocumentSection {
                blocks: self.blocks,
                ..DocumentSection::default()
            }],
            pages: Vec::new(),
            diagnostics,
        };
        document.validate().map_err(|error| {
            SafetyError::new(
                SafetyCode::Malformed,
                "mail-model",
                format!("the converted mail does not form a valid document: {error:?}"),
            )
        })?;
        Ok(document)
    }
}

struct Entry {
    code: DiagnosticCode,
    construct: &'static str,
    action: DiagnosticAction,
    impact: FidelityImpact,
    message: String,
    reason: MailReason,
    params: Vec<(&'static str, ReasonParam)>,
}

impl Entry {
    fn diagnostic(self) -> Diagnostic {
        let reason = self
            .params
            .into_iter()
            .fold(self.reason.reason(), |reason, (name, value)| {
                reason.with(name, value)
            });
        Diagnostic {
            code: self.code,
            severity: DiagnosticSeverity::Warning,
            location: DiagnosticLocation::default(),
            construct: self.construct.into(),
            action: self.action,
            fidelity_impact: self.impact,
            message: self.message,
            reason: Some(reason),
        }
    }
}

impl Findings {
    fn into_diagnostics(self) -> Vec<Diagnostic> {
        let mut entries = Vec::new();
        if self.attachments > 0 {
            entries.push(Entry {
                code: DiagnosticCode::UnsupportedContent,
                construct: "attachments",
                action: DiagnosticAction::Omitted,
                impact: FidelityImpact::PartialContent,
                message: format!(
                    "Attachments are listed by name, type and size and never extracted: {}.",
                    self.attachments
                ),
                reason: MailReason::AttachmentsListed,
                params: vec![("count", self.attachments.into())],
            });
        }
        if self.inline_images > 0 {
            entries.push(Entry {
                code: DiagnosticCode::UnsupportedContent,
                construct: "inline images",
                action: DiagnosticAction::Omitted,
                impact: FidelityImpact::Minor,
                message: format!(
                    "Inline images are counted; only small PNG and JPEG images referenced by the HTML body are embedded: {}.",
                    self.inline_images
                ),
                reason: MailReason::InlineImagesCounted,
                params: vec![("count", self.inline_images.into())],
            });
        }
        if self.signed > 0 {
            entries.push(Entry {
                code: DiagnosticCode::UnsupportedContent,
                construct: "signature",
                action: DiagnosticAction::Omitted,
                impact: FidelityImpact::Minor,
                message: "Signed content is shown and signatures are not verified.".to_owned(),
                reason: MailReason::SignatureNotVerified,
                params: Vec::new(),
            });
        }
        if self.unreadable > 0 {
            entries.push(Entry {
                code: DiagnosticCode::UnsupportedContent,
                construct: "unreadable messages",
                action: DiagnosticAction::Omitted,
                impact: FidelityImpact::PartialContent,
                message: format!(
                    "Messages that could not be read are marked in place: {}.",
                    self.unreadable
                ),
                reason: MailReason::MessageUnreadable,
                params: vec![("count", self.unreadable.into())],
            });
        }
        if self.unclosed > 0 {
            entries.push(Entry {
                code: DiagnosticCode::UnsupportedContent,
                construct: "end of message",
                action: DiagnosticAction::Omitted,
                impact: FidelityImpact::PartialContent,
                message: format!(
                    "The line that ends a multipart message is missing, so the end of the message may be missing too: {}.",
                    self.unclosed
                ),
                reason: MailReason::EndsEarly,
                params: vec![("count", self.unclosed.into())],
            });
        }
        if self.malformed > 0 {
            entries.push(Entry {
                code: DiagnosticCode::UnsupportedContent,
                construct: "header lines",
                action: DiagnosticAction::Omitted,
                impact: FidelityImpact::Minor,
                message: format!(
                    "Header lines that are not valid fields were skipped: {}.",
                    self.malformed
                ),
                reason: MailReason::HeaderMalformed,
                params: vec![("count", self.malformed.into())],
            });
        }
        if self.unknown_encodings > 0 {
            entries.push(Entry {
                code: DiagnosticCode::UnsupportedContent,
                construct: "transfer encoding",
                action: DiagnosticAction::Substituted,
                impact: FidelityImpact::Minor,
                message: format!(
                    "Text parts that name an unknown transfer encoding are shown as written: {}.",
                    self.unknown_encodings
                ),
                reason: MailReason::EncodingUnknown,
                params: vec![("count", self.unknown_encodings.into())],
            });
        }
        if self.losses.assumed {
            entries.push(Entry {
                code: DiagnosticCode::UnsupportedContent,
                construct: "text encoding",
                action: DiagnosticAction::Substituted,
                impact: FidelityImpact::Minor,
                message: "A header or a text part is not valid UTF-8 and no declared charset fits it; it was read as windows-1252.".to_owned(),
                reason: MailReason::CharsetAssumed,
                params: vec![("encoding", "windows-1252".into())],
            });
        }
        for (label, _) in self.losses.unsupported {
            entries.push(Entry {
                code: DiagnosticCode::UnsupportedContent,
                construct: "text encoding",
                action: DiagnosticAction::Substituted,
                impact: FidelityImpact::PartialContent,
                message: format!(
                    "The {label} charset is not read; only its ASCII characters are kept."
                ),
                reason: MailReason::CharsetUnsupported,
                params: vec![("encoding", label.into())],
            });
        }
        for (label, count) in self.losses.replaced {
            entries.push(Entry {
                code: DiagnosticCode::UnsupportedContent,
                construct: "invalid bytes",
                action: DiagnosticAction::Substituted,
                impact: FidelityImpact::Minor,
                message: format!(
                    "Bytes that are not valid {label} were replaced with U+FFFD: {count}."
                ),
                reason: MailReason::InvalidBytesReplaced,
                params: vec![("encoding", label.into()), ("count", count.into())],
            });
        }
        entries.into_iter().map(Entry::diagnostic).collect()
    }
}

#[cfg(test)]
mod tests;
