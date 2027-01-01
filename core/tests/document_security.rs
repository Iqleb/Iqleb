#![cfg(feature = "fuzzing")]

use iqleb_core::fuzz::document_security;

#[test]
fn malformed_document_boundary_inputs_return_cleanly() {
    let cases: &[(&str, &[u8])] = &[
        ("empty", b""),
        ("truncated-zip", b"PK\x03\x04\0\0\0"),
        (
            "external-relationship",
            br#"<Relationships><Relationship Id="rId1" TargetMode="External" Target="https://example.invalid/a"/></Relationships>"#,
        ),
        (
            "entity-declaration",
            br#"<!DOCTYPE x [<!ENTITY boom "boom">]><x>&boom;</x>"#,
        ),
        (
            "minimal-pdf",
            b"%PDF-1.7\n1 0 obj<</Type/Catalog>>endobj\n%%EOF\n",
        ),
        ("pdf-active-action-bytecode", b"%PDF-1.7\n/Launch\n%%EOF\x06\x01\0"),
    ];

    for (name, bytes) in cases {
        let outcome = std::panic::catch_unwind(|| document_security(bytes));
        let result = outcome.unwrap_or_else(|_| panic!("{name} escaped as a panic"));
        if let Err(error) = result {
            assert!(!error.trim().is_empty(), "{name} returned an empty error");
        }
    }
}
