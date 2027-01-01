use super::*;

pub(in crate::rich_content::pdf) fn warn(
    assembly: &mut PdfAssembly<'_, '_>,
    page: Option<u32>,
    construct: &str,
    action: DiagnosticAction,
    impact: FidelityImpact,
    message: &str,
    reason: DiagnosticReason,
) -> Result<(), SafetyError> {
    if assembly.diagnostics.len() >= MAX_DIAGNOSTICS {
        collapse_page_warnings(assembly)?;
    }
    push_diagnostic(
        &mut assembly.diagnostics,
        diagnostic(page, construct, action, impact, message, reason)?,
    )
}

pub(in crate::rich_content::pdf) fn push_diagnostic(
    diagnostics: &mut Vec<Diagnostic>,
    diagnostic: Diagnostic,
) -> Result<(), SafetyError> {
    if diagnostics.len() >= MAX_DIAGNOSTICS {
        return Err(SafetyError::limit(
            "pdf-diagnostics",
            "diagnostics",
            diagnostics.len() as u64 + 1,
            MAX_DIAGNOSTICS as u64,
        ));
    }
    diagnostics.push(diagnostic);
    Ok(())
}

pub(in crate::rich_content::pdf) fn diagnostic(
    page: Option<u32>,
    construct: &str,
    action: DiagnosticAction,
    impact: FidelityImpact,
    message: &str,
    reason: DiagnosticReason,
) -> Result<Diagnostic, SafetyError> {
    let diagnostic = Diagnostic {
        code: if action == DiagnosticAction::Rasterized {
            DiagnosticCode::FidelityLoss
        } else {
            DiagnosticCode::UnsupportedContent
        },
        severity: DiagnosticSeverity::Warning,
        location: DiagnosticLocation {
            page,
            ..DiagnosticLocation::default()
        },
        construct: construct.to_owned(),
        action,
        fidelity_impact: impact,
        message: message.to_owned(),
        reason: Some(reason),
    };
    diagnostic.validate().map_err(|_| {
        SafetyError::new(
            SafetyCode::Malformed,
            "pdf-diagnostics",
            "invalid PDF diagnostic",
        )
    })?;
    Ok(diagnostic)
}
