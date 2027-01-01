use std::collections::BTreeMap;

use super::super::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticSeverity,
    FidelityImpact,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Omission {
    Notes,
    Comments,
    TrackedChanges,
    Drawing,
    FormControl,
    TextBox,
    ImageFormat,
    ImageMissing,
    ImageTooLarge,
    ImageInCell,
    RemoteImage,
    UnsafeLink,
    TableSpan,
    NestedTable,
    TableRepeat,
    Formatting,
    HeadingDepth,
    SectionHeaders,
    HeaderTable,
    NumberFormat,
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
        use DiagnosticAction::{Flattened, Normalized, Omitted};
        use DiagnosticCode::{ExternalResource, UnsafeContent, UnsupportedContent};
        use FidelityImpact::{Minor, PartialContent};
        match self {
            Self::Notes => (
                UnsupportedContent,
                "footnote",
                Flattened,
                Minor,
                "note(s) were written as text after the main body, without note links",
            ),
            Self::Comments => (
                UnsupportedContent,
                "comment",
                Omitted,
                PartialContent,
                "comment(s) were dropped because the document model carries no annotations",
            ),
            Self::TrackedChanges => (
                UnsupportedContent,
                "tracked change",
                Normalized,
                Minor,
                "tracked-change region(s) were read as accepted; deleted text and change history were dropped",
            ),
            Self::Drawing => (
                UnsupportedContent,
                "drawing or embedded object",
                Omitted,
                PartialContent,
                "drawing shape(s), chart(s), formula(s) or embedded object(s) were dropped",
            ),
            Self::FormControl => (
                UnsupportedContent,
                "form control",
                Omitted,
                Minor,
                "form control(s) were dropped",
            ),
            Self::TextBox => (
                UnsupportedContent,
                "text box",
                Flattened,
                Minor,
                "text box(es) were written as ordinary paragraphs",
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
                "image reference(s) name a part that is not in the package",
            ),
            Self::ImageTooLarge => (
                UnsupportedContent,
                "image size",
                Omitted,
                PartialContent,
                "image(s) were dropped because the document's images exceed the retained count or size limit",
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
                "image(s) that are not stored in the package were dropped and never fetched",
            ),
            Self::UnsafeLink => (
                UnsafeContent,
                "link target",
                Omitted,
                Minor,
                "link target(s) were dropped because only http, https, mailto and in-document links are kept",
            ),
            Self::TableSpan => (
                UnsupportedContent,
                "table cell span",
                Flattened,
                Minor,
                "merged table cell(s) were written as separate cells",
            ),
            Self::NestedTable => (
                UnsupportedContent,
                "nested table",
                Flattened,
                Minor,
                "nested table(s) were written as paragraphs of the enclosing cell",
            ),
            Self::TableRepeat => (
                UnsupportedContent,
                "repeated table cells",
                Omitted,
                Minor,
                "repeated row(s) or cell(s) beyond the repeat limit were dropped",
            ),
            Self::Formatting => (
                UnsupportedContent,
                "text formatting",
                Omitted,
                Minor,
                "superscript or subscript span(s) were written as plain text",
            ),
            Self::HeadingDepth => (
                UnsupportedContent,
                "heading level",
                Normalized,
                Minor,
                "heading(s) deeper than level 6 were written as level 6",
            ),
            Self::SectionHeaders => (
                UnsupportedContent,
                "section header or footer",
                Omitted,
                Minor,
                "master page(s) beyond the master page limit were not read, and sections that use them keep the headers and footers of the section before",
            ),
            Self::HeaderTable => (
                UnsupportedContent,
                "header or footer table",
                Flattened,
                Minor,
                "table(s) in a page header or footer were written as paragraphs",
            ),
            Self::NumberFormat => (
                UnsupportedContent,
                "chapter number format",
                Normalized,
                Minor,
                "chapter number(s) in a number format that is not supported were written with the digits 0 to 9",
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

    pub(super) fn into_diagnostics(self, part: &str) -> Vec<Diagnostic> {
        self.0
            .into_iter()
            .map(|(omission, count)| {
                let (code, construct, action, fidelity_impact, message) = omission.describe();
                Diagnostic {
                    code,
                    severity: DiagnosticSeverity::Warning,
                    location: DiagnosticLocation {
                        package_part: Some(part.to_owned()),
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
