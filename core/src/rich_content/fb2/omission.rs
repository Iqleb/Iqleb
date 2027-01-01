use std::collections::BTreeMap;

use super::super::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticSeverity,
    FidelityImpact,
};
use super::PART;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Omission {
    Notes,
    ImageFormat,
    ImageMissing,
    ImageTooLarge,
    ImageInCell,
    RemoteImage,
    UnsafeLink,
    TableSpan,
    Formatting,
}

impl Omission {
    fn describe(
        self,
    ) -> (
        DiagnosticCode,
        &'static str,
        DiagnosticAction,
        FidelityImpact,
        &'static str,
    ) {
        use DiagnosticAction::{Flattened, Omitted};
        use DiagnosticCode::{ExternalResource, UnsafeContent, UnsupportedContent};
        use FidelityImpact::{Minor, PartialContent};
        match self {
            Self::Notes => (
                UnsupportedContent,
                "footnote",
                Flattened,
                Minor,
                "note body or bodies were written as text after the main body, without note links",
            ),
            Self::ImageFormat => (
                UnsupportedContent,
                "image format",
                Omitted,
                PartialContent,
                "image(s) were dropped because only PNG and JPEG are carried",
            ),
            Self::ImageMissing => (
                UnsupportedContent,
                "missing image",
                Omitted,
                Minor,
                "image reference(s) name a binary that is not in the book",
            ),
            Self::ImageTooLarge => (
                UnsupportedContent,
                "image size",
                Omitted,
                PartialContent,
                "image(s) were dropped because the book's images exceed the retained count or size limit",
            ),
            Self::ImageInCell => (
                UnsupportedContent,
                "image in table cell",
                Omitted,
                PartialContent,
                "image(s) inside table cells were dropped because a cell carries text only",
            ),
            Self::RemoteImage => (
                ExternalResource,
                "remote image",
                Omitted,
                PartialContent,
                "image(s) that are not stored in the book were dropped and never fetched",
            ),
            Self::UnsafeLink => (
                UnsafeContent,
                "link target",
                Omitted,
                Minor,
                "link target(s) were dropped because only http, https and mailto links are kept",
            ),
            Self::TableSpan => (
                UnsupportedContent,
                "table cell span",
                Flattened,
                Minor,
                "merged table cell(s) were written as separate cells",
            ),
            Self::Formatting => (
                UnsupportedContent,
                "text formatting",
                Omitted,
                Minor,
                "strikethrough, subscript or superscript span(s) were written as plain text",
            ),
        }
    }
}

#[derive(Default)]
pub(super) struct Counts(BTreeMap<Omission, u64>);

impl Counts {
    pub(super) fn record(&mut self, omission: Omission) {
        self.record_many(omission, 1);
    }

    pub(super) fn record_many(&mut self, omission: Omission, count: u64) {
        if count > 0 {
            let entry = self.0.entry(omission).or_default();
            *entry = entry.saturating_add(count);
        }
    }

    pub(super) fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.0
            .into_iter()
            .map(|(omission, count)| {
                let (code, construct, action, fidelity_impact, message) = omission.describe();
                Diagnostic {
                    code,
                    severity: DiagnosticSeverity::Warning,
                    location: DiagnosticLocation {
                        package_part: Some(PART.to_owned()),
                        ..DiagnosticLocation::default()
                    },
                    construct: construct.to_owned(),
                    action,
                    fidelity_impact,
                    message: format!("{count} {message}."),
                    reason: None,
                }
            })
            .collect()
    }
}
