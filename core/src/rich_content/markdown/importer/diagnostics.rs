use super::*;

impl MarkdownImporter {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn warn(
        &mut self,
        code: DiagnosticCode,
        construct: &str,
        action: DiagnosticAction,
        fidelity_impact: FidelityImpact,
        message: &str,
        reason: MarkdownReason,
        range: Range<usize>,
    ) {
        let diagnostic = Diagnostic {
            code,
            severity: DiagnosticSeverity::Warning,
            location: markdown_location(range),
            construct: construct.into(),
            action,
            fidelity_impact,
            message: message.into(),
            reason: Some(reason.reason()),
        };
        if !self
            .diagnostics
            .iter()
            .any(|existing| same_construct(existing, &diagnostic))
        {
            self.diagnostics.push(diagnostic);
        }
    }
}
