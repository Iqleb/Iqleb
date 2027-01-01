use super::support::*;
use super::*;

#[test]
fn nodes_without_a_type_are_classified_by_their_keys() {
    let (data, _) = first_revision("Untyped");
    let text = String::from_utf8(data).unwrap();
    let removals = [
        ("<< /Type /Catalog", "<<"),
        ("<< /Type /Pages", "<<"),
        ("<< /Type /Page ", "<< "),
    ];
    let mut all = text.clone();
    for (typed, bare) in removals {
        let bare = format!("{bare:<width$}", width = typed.len());
        let stripped = text.replacen(typed, &bare, 1);
        assert_ne!(stripped, text);
        assert_text(stripped.as_bytes(), "Untyped", "absent");
        all = all.replacen(typed, &bare, 1);
    }
    assert_text(all.as_bytes(), "Untyped", "absent");
}

#[test]
fn a_node_without_a_type_or_distinguishing_keys_is_still_refused() {
    let (data, _) = first_revision("Original");
    let text = String::from_utf8(data)
        .unwrap()
        .replace("/Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R", "/Parent 2 0 R");
    let error = document_text(text.as_bytes(), &ProcessingLimits::default()).unwrap_err();
    assert_eq!(error.code(), SafetyCode::Malformed);
}
