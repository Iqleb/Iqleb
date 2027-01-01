use iqleb_core::rich_content::{
    emit_diagnostic_reasons, Diagnostic, DiagnosticAction, DiagnosticLocation, DiagnosticReason,
    FidelityImpact,
};
use serde_json::json;

fn diagnostic() -> Diagnostic {
    Diagnostic::unsupported(
        DiagnosticLocation::default(),
        "list",
        DiagnosticAction::Flattened,
        FidelityImpact::PartialContent,
        "List structure is not represented; item paragraphs are retained in flow order.",
    )
    .expect("valid warning")
    .with_reason(
        DiagnosticReason::new("markdown-list-flattened")
            .with("count", 2u32)
            .with("name", "x"),
    )
}

#[test]
fn the_reason_is_hidden_until_the_desktop_asks_for_it() {
    let hidden = serde_json::to_value(diagnostic()).unwrap();
    assert!(hidden.get("reason").is_none());
    assert_eq!(hidden["construct"], "list");

    emit_diagnostic_reasons();
    let shown = serde_json::to_value(diagnostic()).unwrap();
    assert_eq!(
        shown["reason"],
        json!({"id": "markdown-list-flattened", "params": {"count": 2, "name": "x"}})
    );
}
