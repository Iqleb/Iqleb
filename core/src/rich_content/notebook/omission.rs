use std::collections::BTreeMap;

use super::super::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticSeverity,
    FidelityImpact,
};
use super::PART;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Omission {
    ActiveOutput,
    OtherOutput,
    Image,
    Attachment,
    CellType,
}

impl Omission {
    fn describe(self) -> (DiagnosticCode, &'static str, FidelityImpact, &'static str) {
        use DiagnosticCode::{UnsafeContent, UnsupportedContent};
        use FidelityImpact::{Minor, PartialContent};
        match self {
            Self::ActiveOutput => (
                UnsafeContent,
                "active output",
                PartialContent,
                "HTML, SVG, JavaScript or widget output(s) were dropped and never run or rendered because they can carry active content",
            ),
            Self::OtherOutput => (
                UnsupportedContent,
                "output type",
                Minor,
                "output(s) had no text or PNG or JPEG image form and were dropped",
            ),
            Self::Image => (
                UnsupportedContent,
                "image",
                PartialContent,
                "image(s) were dropped because they are not valid PNG or JPEG data or exceed the image size limits",
            ),
            Self::Attachment => (
                UnsupportedContent,
                "cell attachment",
                Minor,
                "cell attachment(s) were dropped because only PNG and JPEG images are carried",
            ),
            Self::CellType => (
                UnsupportedContent,
                "cell type",
                Minor,
                "cell(s) were dropped because they are not markdown, code or raw cells",
            ),
        }
    }
}

#[derive(Default)]
pub(super) struct Counts(BTreeMap<Omission, u64>);

impl Counts {
    pub(super) fn record(&mut self, omission: Omission) {
        let entry = self.0.entry(omission).or_default();
        *entry = entry.saturating_add(1);
    }

    pub(super) fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.0
            .into_iter()
            .map(|(omission, count)| {
                let (code, construct, fidelity_impact, message) = omission.describe();
                Diagnostic {
                    code,
                    severity: DiagnosticSeverity::Warning,
                    location: DiagnosticLocation {
                        package_part: Some(PART.to_owned()),
                        ..DiagnosticLocation::default()
                    },
                    construct: construct.to_owned(),
                    action: DiagnosticAction::Omitted,
                    fidelity_impact,
                    message: format!("{count} {message}."),
                    reason: None,
                }
            })
            .collect()
    }
}
