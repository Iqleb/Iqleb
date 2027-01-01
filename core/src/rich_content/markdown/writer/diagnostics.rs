use super::*;

impl<'a> MarkdownWriter<'a> {
    pub(super) fn warn_document(
        &mut self,
        construct: &str,
        action: DiagnosticAction,
        impact: FidelityImpact,
        message: &str,
        reason: MarkdownReason,
    ) {
        self.warn_location(
            "document".into(),
            construct,
            action,
            impact,
            message,
            reason,
        );
    }

    pub(super) fn warn_location(
        &mut self,
        object: String,
        construct: &str,
        action: DiagnosticAction,
        fidelity_impact: FidelityImpact,
        message: &str,
        reason: MarkdownReason,
    ) {
        let diagnostic = Diagnostic {
            code: DiagnosticCode::UnsupportedContent,
            severity: DiagnosticSeverity::Warning,
            location: DiagnosticLocation {
                object: Some(object),
                ..DiagnosticLocation::default()
            },
            construct: construct.into(),
            action,
            fidelity_impact,
            message: message.into(),
            reason: Some(reason.reason()),
        };
        if self
            .diagnostics
            .iter()
            .any(|existing| same_construct(existing, &diagnostic))
        {
            return;
        }
        if self.diagnostics.len() >= MAX_DIAGNOSTICS {
            self.diagnostic_limit_exceeded = true;
            return;
        }
        self.diagnostics.push(diagnostic);
    }
}
