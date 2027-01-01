use super::support::*;

#[test]
fn external_entities_are_refused() {
    let source = "<?xml version=\"1.0\"?>\n<!DOCTYPE FictionBook [<!ENTITY xxe SYSTEM \"file:///etc/passwd\">]>\n<FictionBook><body><section><p>&xxe;</p></section></body></FictionBook>";
    let (code, message) = refusal(source);
    assert_eq!(code, "unsupported-feature");
    assert!(message.contains("DOCTYPE"), "{message}");
}

#[test]
fn an_undeclared_entity_is_refused() {
    let (code, message) = refusal(body("<section><p>&custom;</p></section>"));
    assert_eq!(code, "unsupported-feature");
    assert!(message.contains("entities"), "{message}");
}

#[test]
fn a_document_that_is_not_fictionbook_is_refused() {
    let (code, message) = refusal("<?xml version=\"1.0\"?><html><body><p>x</p></body></html>");
    assert_eq!(code, "malformed");
    assert!(message.contains("not FictionBook"), "{message}");
}

#[test]
fn a_truncated_book_is_refused() {
    let source = body("<section><p>text</p></section>");
    let (code, _) = refusal(&source[..source.len() - 20]);
    assert_eq!(code, "malformed");
}

#[test]
fn deep_nesting_is_refused_within_the_xml_limit() {
    let open = "<section>".repeat(64);
    let close = "</section>".repeat(64);
    let (code, message) = refusal(body(&format!("{open}<p>deep</p>{close}")));
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("depth"), "{message}");
}

#[test]
fn an_empty_file_is_refused() {
    let (code, _) = refusal(b"");
    assert_eq!(code, "malformed");
}

#[test]
fn binary_garbage_is_refused() {
    let (code, _) = refusal([0u8, 159, 146, 150, 1, 2, 3]);
    assert_eq!(code, "malformed");
}

#[test]
fn a_file_over_the_input_limit_is_refused_before_it_is_read() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let path = dir.path().join("huge.fb2");
    std::fs::File::create(&path)
        .and_then(|file| file.set_len(64 * 1024 * 1024 + 1))
        .expect("sparse file");
    match iqleb_core::rich_content::read_fb2(&path).expect_err("refused") {
        iqleb_core::rich_content::Fb2ReadError::Refused { code, stage, .. } => {
            assert_eq!((code, stage), ("limit-exceeded", "fb2-input"));
        }
        other => panic!("unexpected error {other}"),
    }
}
