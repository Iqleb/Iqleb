use crate::common::error_fields::{refuse, tag};
use iqleb_core::OutputFormat;

#[test]
fn a_fixed_width_file_without_widths_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let error = refuse(dir.path(), "a.fwf", b"abc 12\n", OutputFormat::Json);
    assert_eq!(tag(&error).as_deref(), Some("not-read-as-table"), "{error}");
}
