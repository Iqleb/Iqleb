use std::collections::{BTreeMap, BTreeSet};

use crate::rich_content::docx::MAX_NAMED_SYMBOL_FIELDS;
use crate::rich_content::reasons::{DocxReason, RtfReason};
use crate::rich_content::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticSeverity,
    DroppedCharacter, DroppedPosition, FidelityImpact,
};

const MAX_NAMED_UNKNOWN: usize = 16;
const OTHER_UNKNOWN: &str = "other groups";

#[derive(Default)]
pub(super) struct Dropped {
    pub headers_footers: usize,
    pub objects: usize,
    pub fields: usize,
    pub pictures: usize,
    pub footnotes: usize,
    pub text_formatting: usize,
    pub hidden_text: usize,
    pub deleted_text: usize,
    pub unsafe_links: usize,
    pub unmapped_symbols: usize,
    pub attachments_omitted: usize,
    symbol_fields: BTreeSet<(String, String)>,
    controls: BTreeMap<char, usize>,
    unknown: BTreeMap<String, u64>,
}

impl Dropped {
    pub(super) fn record_symbol_field(&mut self, font: String, code: String) {
        let key = (font, code);
        if self.symbol_fields.len() < MAX_NAMED_SYMBOL_FIELDS || self.symbol_fields.contains(&key) {
            self.symbol_fields.insert(key);
        } else {
            self.unmapped_symbols += 1;
        }
    }

    pub(super) fn record_unknown(&mut self, name: String) {
        let name = if self.unknown.len() < MAX_NAMED_UNKNOWN || self.unknown.contains_key(&name) {
            name
        } else {
            OTHER_UNKNOWN.to_owned()
        };
        *self.unknown.entry(name).or_default() += 1;
    }

    pub(super) fn record_controls(&mut self, dropped: &[DroppedCharacter]) {
        for character in dropped {
            *self.controls.entry(character.character).or_default() += character.count;
        }
    }

    pub(super) fn diagnostics(&self) -> Vec<Diagnostic> {
        let counted = [
            (
                self.headers_footers,
                RtfReason::HeadersFootersOmitted,
                DiagnosticCode::UnsupportedContent,
                "headers and footers",
                "Header and footer content is not carried into the document; parts omitted",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
            ),
            (
                self.objects,
                RtfReason::ObjectOmitted,
                DiagnosticCode::UnsafeContent,
                "embedded object",
                "Embedded OLE objects are never read or run; objects omitted",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
            ),
            (
                self.fields,
                RtfReason::FieldFlattened,
                DiagnosticCode::UnsupportedContent,
                "field",
                "Fields other than hyperlinks are never evaluated and keep their stored result text; fields flattened",
                DiagnosticAction::Flattened,
                FidelityImpact::Minor,
            ),
            (
                self.pictures,
                RtfReason::PictureOmitted,
                DiagnosticCode::UnsupportedContent,
                "picture",
                "Only PNG and JPEG pictures outside tables are carried; pictures omitted",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
            ),
            (
                self.footnotes,
                RtfReason::FootnoteOmitted,
                DiagnosticCode::UnsupportedContent,
                "footnote",
                "Footnote and endnote content is not carried into the document; notes omitted",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
            ),
            (
                self.text_formatting,
                RtfReason::TextFormattingOmitted,
                DiagnosticCode::UnsupportedContent,
                "text formatting",
                "Fonts, colours and highlight are not carried; text spans affected",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
            ),
            (
                self.hidden_text,
                RtfReason::HiddenTextOmitted,
                DiagnosticCode::UnsupportedContent,
                "hidden text",
                "Hidden text is dropped; spans omitted",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
            ),
            (
                self.deleted_text,
                RtfReason::DeletedTextOmitted,
                DiagnosticCode::UnsupportedContent,
                "tracked changes",
                "Text deleted or moved away with tracked changes is omitted; spans omitted",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
            ),
            (
                self.unsafe_links,
                RtfReason::LinkUnsafeOmitted,
                DiagnosticCode::UnsafeContent,
                "unsafe hyperlink target",
                "Only inert http, https, mailto and in-document links are kept and the link text remains; links dropped",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
            ),
            (
                self.unmapped_symbols,
                RtfReason::SymbolUnmapped,
                DiagnosticCode::UnsupportedContent,
                "symbol",
                "Symbol and Wingdings codes without a Unicode character are omitted; characters omitted",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
            ),
            (
                self.attachments_omitted,
                RtfReason::AttachmentOmitted,
                DiagnosticCode::UnsupportedContent,
                "bundle attachment",
                "Only PNG and JPEG attachments inside an RTFD bundle outside tables are carried; attachments omitted",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
            ),
        ];
        let mut diagnostics: Vec<Diagnostic> = counted
            .into_iter()
            .filter(|(count, ..)| *count > 0)
            .map(
                |(count, reason, code, construct, message, action, fidelity_impact)| Diagnostic {
                    code,
                    severity: DiagnosticSeverity::Warning,
                    location: DiagnosticLocation::default(),
                    construct: construct.to_owned(),
                    action,
                    fidelity_impact,
                    message: format!("{message}: {count}."),
                    reason: Some(reason.reason().with("count", count)),
                },
            )
            .collect();
        diagnostics.extend(self.symbol_fields.iter().map(|(font, code)| Diagnostic {
            code: DiagnosticCode::UnsupportedContent,
            severity: DiagnosticSeverity::Warning,
            location: DiagnosticLocation::default(),
            construct: format!("sym: {font} {code}"),
            action: DiagnosticAction::Omitted,
            fidelity_impact: FidelityImpact::PartialContent,
            message: "This symbol is a private-use code without a mapping for its font, or not a valid Unicode character, and was omitted.".to_owned(),
            reason: Some(
                DocxReason::SymbolUnmapped
                    .reason()
                    .with("font", font.as_str())
                    .with("code", code.as_str()),
            ),
        }));
        diagnostics.extend(self.controls.iter().map(|(&character, &count)| {
            let dropped = DroppedCharacter {
                character,
                count,
                first_offset: 0,
            };
            Diagnostic {
                code: DiagnosticCode::UnsupportedContent,
                severity: DiagnosticSeverity::Warning,
                location: DiagnosticLocation::default(),
                construct: dropped.construct(),
                action: dropped.action(),
                fidelity_impact: dropped.fidelity_impact(),
                message: dropped.message(&DroppedPosition::Unlocated),
                reason: Some(dropped.reason(&DroppedPosition::Unlocated)),
            }
        }));
        diagnostics.extend(
            self.unknown
                .iter()
                .map(|(name, &count)| Diagnostic::content_left_out(name, count)),
        );
        diagnostics
    }
}
