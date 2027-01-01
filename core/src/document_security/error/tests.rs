use super::*;

#[test]
fn as_str_covers_every_variant() {
    let pairs = [
        (SafetyCode::Cancelled, "cancelled"),
        (SafetyCode::TimedOut, "timed-out"),
        (SafetyCode::LimitExceeded, "limit-exceeded"),
        (SafetyCode::Malformed, "malformed"),
        (SafetyCode::UnsafePath, "unsafe-path"),
        (SafetyCode::ExternalResource, "external-resource"),
        (SafetyCode::ActiveContent, "active-content"),
        (SafetyCode::Encrypted, "encrypted"),
        (SafetyCode::UnsupportedFeature, "unsupported-feature"),
        (SafetyCode::UnsupportedContent, "unsupported-content"),
        (SafetyCode::ParserPanic, "parser-panic"),
        (SafetyCode::Io, "io"),
    ];
    for (code, expected) in pairs {
        assert_eq!(code.as_str(), expected);
    }
}

#[test]
fn new_leaves_optional_fields_empty() {
    let error = SafetyError::new(SafetyCode::Malformed, "read", "the header is truncated");
    assert_eq!(error.code(), SafetyCode::Malformed);
    assert_eq!(error.stage(), "read");
    assert_eq!(error.resource(), None);
    assert_eq!(error.observed(), None);
    assert_eq!(error.limit_value(), None);
    assert_eq!(error.target_value(), None);
    assert_eq!(
        error.to_string(),
        "malformed at read: the header is truncated"
    );
}

#[test]
fn detail_is_the_reason_without_code_or_stage() {
    let error = SafetyError::new(SafetyCode::Malformed, "read", "the header is truncated");
    assert_eq!(error.detail(), "the header is truncated");
}

#[test]
fn limit_fills_resource_and_bounds() {
    let error = SafetyError::limit("expand", "nesting depth", 64, 32);
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert_eq!(error.stage(), "expand");
    assert_eq!(error.resource(), Some("nesting depth"));
    assert_eq!(error.observed(), Some(64));
    assert_eq!(error.limit_value(), Some(32));
    assert_eq!(error.target_value(), None);
    assert_eq!(
        error.to_string(),
        "limit-exceeded at expand: nesting depth is 64, above the 32 limit"
    );
}

#[test]
fn target_fills_only_target_and_display_omits_it() {
    let error = SafetyError::target(
        SafetyCode::UnsafePath,
        "extract",
        "../../etc/passwd",
        "escapes the archive root",
    );
    assert_eq!(error.code(), SafetyCode::UnsafePath);
    assert_eq!(error.resource(), None);
    assert_eq!(error.observed(), None);
    assert_eq!(error.limit_value(), None);
    assert_eq!(error.target_value(), Some("../../etc/passwd"));
    let rendered = error.to_string();
    assert_eq!(rendered, "unsafe-path at extract: escapes the archive root");
    assert!(!rendered.contains("passwd"));
}
