use super::*;

pub(super) fn same_construct(left: &Diagnostic, right: &Diagnostic) -> bool {
    left.code == right.code
        && left.severity == right.severity
        && left.construct == right.construct
        && left.action == right.action
        && left.fidelity_impact == right.fidelity_impact
        && left.message == right.message
}

pub(super) fn line_and_column(text: &str, offset: usize) -> (usize, usize) {
    let mut end = offset;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let before = &text[..end];
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .chars()
        .count()
        + 1;
    (line, column)
}

pub(super) fn markdown_location(range: Range<usize>) -> DiagnosticLocation {
    DiagnosticLocation {
        object: Some(format!("markdown bytes {}..{}", range.start, range.end)),
        ..DiagnosticLocation::default()
    }
}
