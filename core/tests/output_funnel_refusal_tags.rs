use crate::common::error_fields::{assert_tag, refuse};
use iqleb_core::OutputFormat;

#[test]
fn a_binary_json_name_with_a_nul_byte_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let error = refuse(
        dir.path(),
        "t.jsonl",
        b"{\"a\\u0000b\":1}\n",
        OutputFormat::Bson,
    );
    assert_tag(&error, "output-refused", "NUL byte");
}
