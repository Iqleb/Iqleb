use super::reasons::PdfReason;
use super::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticReason,
    DiagnosticSeverity, FidelityImpact,
};

pub(super) fn omitted(
    construct: &str,
    page: Option<u32>,
    message: String,
    reason: DiagnosticReason,
) -> Diagnostic {
    Diagnostic {
        code: DiagnosticCode::UnsupportedContent,
        severity: DiagnosticSeverity::Warning,
        location: DiagnosticLocation {
            page,
            ..DiagnosticLocation::default()
        },
        construct: construct.into(),
        action: DiagnosticAction::Omitted,
        fidelity_impact: FidelityImpact::PartialContent,
        message,
        reason: Some(reason),
    }
}

pub(super) fn drawings_left_out(drawn_pages: &[u32]) -> Option<Diagnostic> {
    let first = drawn_pages.first()?;
    let count = drawn_pages.len();
    Some(omitted(
        "PDF drawings",
        Some(*first),
        format!(
            "Lines, shapes and shadings drawn on {count} PDF {} were left out; the first is on page {first}.",
            if count == 1 { "page" } else { "pages" }
        ),
        PdfReason::DrawingsOmitted
            .reason()
            .with("count", count)
            .with("page", *first),
    ))
}
