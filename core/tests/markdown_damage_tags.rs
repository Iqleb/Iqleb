use crate::common::error_fields::{refuse, tag};
use iqleb_core::OutputFormat;

#[test]
fn a_markdown_file_that_is_not_utf8_is_refused_without_the_foreign_tag() {
    let directory = tempfile::tempdir().expect("scratch directory");
    let original = b"# Title\n\nSome body text with a list:\n\n- one\n- two\n";
    for index in 0..original.len() {
        let mut damaged = original.to_vec();
        damaged[index] = 0xff;
        let error = refuse(directory.path(), "note.md", &damaged, OutputFormat::Docx);
        assert_eq!(error.kind(), "document-refused", "{error}");
        assert_ne!(tag(&error).as_deref(), Some("foreign"), "{error}");
        assert!(error.to_string().contains("not valid UTF-8"), "{error}");
    }
}
