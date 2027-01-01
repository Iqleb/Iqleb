use std::collections::BTreeMap;

use crate::document_security::{SafetyCode, SafetyError};
use crate::rich_content::reasons::EpubReason;

use super::super::{
    CanvasSize, Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation,
    DiagnosticSeverity, DocumentBlock, EmbeddedMedia, FidelityImpact, MediaId, TextDirection,
};

pub(super) const MAX_MODEL_NODES: u64 = 500_000;
pub(super) const MAX_RETAINED_MEDIA_BYTES: u64 = 64 * 1024 * 1024;
pub(super) const MAX_HELD_TEXT_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Omission {
    Script,
    Svg,
    Math,
    Media,
    EmbeddedObject,
    RemoteImage,
    ImageFormat,
    ImageMissing,
    ImageTooLarge,
    ImageInCell,
    UnsafeLink,
    NestedTable,
    TableSpan,
    BlockQuote,
    Form,
    Style,
    TextFormatting,
    SkippedPart,
    RemoteResource,
}

struct Description {
    code: DiagnosticCode,
    construct: &'static str,
    action: DiagnosticAction,
    impact: FidelityImpact,
    reason: EpubReason,
    message: &'static str,
}

impl Omission {
    fn describe(self) -> Description {
        use DiagnosticAction::{Flattened, Normalized, Omitted};
        use DiagnosticCode::{ExternalResource, UnsafeContent, UnsupportedContent};
        use FidelityImpact::{Minor, PartialContent};
        let (code, construct, action, impact, reason, message) = match self {
            Self::Script => (
                UnsafeContent,
                "script",
                Omitted,
                Minor,
                EpubReason::ScriptOmitted,
                "script element(s) were dropped and never run",
            ),
            Self::Svg => (
                UnsupportedContent,
                "svg",
                Omitted,
                PartialContent,
                EpubReason::SvgOmitted,
                "SVG graphic(s) were dropped because the Document model carries only PNG and JPEG images",
            ),
            Self::Math => (
                UnsupportedContent,
                "mathml",
                Omitted,
                PartialContent,
                EpubReason::MathOmitted,
                "MathML formula(s) were dropped",
            ),
            Self::Media => (
                UnsupportedContent,
                "audio or video",
                Omitted,
                PartialContent,
                EpubReason::MediaOmitted,
                "audio or video element(s) were dropped",
            ),
            Self::EmbeddedObject => (
                UnsafeContent,
                "embedded object",
                Omitted,
                PartialContent,
                EpubReason::EmbeddedObjectOmitted,
                "frame or embedded object element(s) were dropped and never loaded",
            ),
            Self::RemoteImage => (
                ExternalResource,
                "remote image",
                Omitted,
                PartialContent,
                EpubReason::RemoteImageOmitted,
                "image(s) that are not stored in the package were dropped and never fetched",
            ),
            Self::ImageFormat => (
                UnsupportedContent,
                "image format",
                Omitted,
                PartialContent,
                EpubReason::ImageFormatOmitted,
                "image(s) were dropped because only PNG and JPEG are carried",
            ),
            Self::ImageMissing => (
                UnsupportedContent,
                "missing image",
                Omitted,
                Minor,
                EpubReason::ImageMissing,
                "image reference(s) name a file that is not in the package",
            ),
            Self::ImageTooLarge => (
                UnsupportedContent,
                "image size",
                Omitted,
                PartialContent,
                EpubReason::ImageTooLargeOmitted,
                "image(s) were dropped because the book's images exceed the retained size limit",
            ),
            Self::ImageInCell => (
                UnsupportedContent,
                "image in table cell",
                Omitted,
                PartialContent,
                EpubReason::ImageInCellOmitted,
                "image(s) inside table cells were dropped because a cell carries text only",
            ),
            Self::UnsafeLink => (
                UnsafeContent,
                "link target",
                Omitted,
                Minor,
                EpubReason::LinkUnsafeOmitted,
                "link target(s) were dropped because only http, https and mailto links are kept",
            ),
            Self::NestedTable => (
                UnsupportedContent,
                "nested table",
                Flattened,
                Minor,
                EpubReason::NestedTableFlattened,
                "nested table(s) were flattened into the text of the enclosing cell",
            ),
            Self::TableSpan => (
                UnsupportedContent,
                "table cell span",
                Flattened,
                Minor,
                EpubReason::TableSpanFlattened,
                "merged table cell(s) were written as separate cells",
            ),
            Self::BlockQuote => (
                UnsupportedContent,
                "block quote",
                Flattened,
                Minor,
                EpubReason::BlockQuoteFlattened,
                "block quote(s) were written as ordinary paragraphs",
            ),
            Self::Form => (
                UnsupportedContent,
                "form",
                Omitted,
                Minor,
                EpubReason::FormOmitted,
                "form(s) and form control(s), such as checkboxes, were dropped; the text around them was kept",
            ),
            Self::Style => (
                UnsupportedContent,
                "styles",
                Omitted,
                Minor,
                EpubReason::StyleOmitted,
                "style sheet(s) were not applied because the Document model carries no CSS",
            ),
            Self::TextFormatting => (
                UnsupportedContent,
                "text formatting",
                Normalized,
                Minor,
                EpubReason::TextFormattingPlain,
                "piece(s) of struck-out, superscript or subscript text were kept as plain text",
            ),
            Self::SkippedPart => (
                UnsupportedContent,
                "non-text spine item",
                Omitted,
                PartialContent,
                EpubReason::SpineItemSkipped,
                "spine item(s) that are not XHTML documents were skipped",
            ),
            Self::RemoteResource => (
                ExternalResource,
                "remote resource",
                Omitted,
                Minor,
                EpubReason::RemoteResourceIgnored,
                "manifest item(s) stored outside the package were ignored and never fetched",
            ),
        };
        Description {
            code,
            construct,
            action,
            impact,
            reason,
            message,
        }
    }
}

#[derive(Default)]
pub(super) struct Counts(BTreeMap<Omission, (u64, String)>);

impl Counts {
    pub(super) fn record(&mut self, omission: Omission, part: &str) {
        self.record_many(omission, part, 1);
    }

    pub(super) fn record_many(&mut self, omission: Omission, part: &str, count: u64) {
        if count == 0 {
            return;
        }
        let entry = self
            .0
            .entry(omission)
            .or_insert_with(|| (0, part.to_owned()));
        entry.0 = entry.0.saturating_add(count);
    }

    pub(super) fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.0
            .into_iter()
            .map(|(omission, (count, part))| {
                let description = omission.describe();
                Diagnostic {
                    code: description.code,
                    severity: DiagnosticSeverity::Warning,
                    location: DiagnosticLocation {
                        package_part: Some(part),
                        ..DiagnosticLocation::default()
                    },
                    construct: description.construct.to_owned(),
                    action: description.action,
                    fidelity_impact: description.impact,
                    message: format!("{count} {}.", description.message),
                    reason: Some(
                        description
                            .reason
                            .reason()
                            .with("construct", description.construct)
                            .with("count", count),
                    ),
                }
            })
            .collect()
    }
}

#[derive(Default)]
pub(super) struct Book {
    pub(super) blocks: Vec<DocumentBlock>,
    pub(super) media: BTreeMap<MediaId, EmbeddedMedia>,
    pub(super) media_sizes: BTreeMap<MediaId, CanvasSize>,
    pub(super) media_by_part: BTreeMap<String, Option<MediaId>>,
    pub(super) retained_media_bytes: u64,
    pub(super) counts: Counts,
    pub(super) right_to_left: bool,
    nodes: u64,
    text_bytes: u64,
}

impl Book {
    pub(super) fn default_direction(&self) -> Option<TextDirection> {
        self.right_to_left.then_some(TextDirection::RightToLeft)
    }

    pub(super) fn add_nodes(&mut self, count: u64) -> Result<(), SafetyError> {
        self.check_nodes(count)?;
        self.nodes += count;
        Ok(())
    }

    pub(super) fn check_nodes(&self, pending: u64) -> Result<(), SafetyError> {
        let nodes = self.nodes.saturating_add(pending);
        if nodes > MAX_MODEL_NODES {
            return Err(SafetyError::limit(
                "epub-content",
                "document model nodes",
                nodes,
                MAX_MODEL_NODES,
            ));
        }
        Ok(())
    }

    pub(super) fn hold_text(&mut self, bytes: usize) -> Result<(), SafetyError> {
        self.text_bytes = self.text_bytes.saturating_add(bytes as u64);
        if self.text_bytes > MAX_HELD_TEXT_BYTES {
            return Err(SafetyError::limit(
                "epub-content",
                "retained text bytes",
                self.text_bytes,
                MAX_HELD_TEXT_BYTES,
            ));
        }
        Ok(())
    }
}

pub(super) fn malformed(stage: &'static str, part: &str, detail: impl Into<String>) -> SafetyError {
    SafetyError::target(SafetyCode::Malformed, stage, part, detail)
}
