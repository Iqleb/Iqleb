use super::*;

fn assert_ours(error: IqlebError, fragment: &str) {
    assert!(error.to_string().contains(fragment), "{error}");
    assert!(
        error
            .fields()
            .contains(&("detailTag", "workbook-over-limit".to_string())),
        "{error}"
    );
}

#[test]
fn a_styles_part_past_its_limit_is_tagged_as_ours() {
    let declared = read_styles_bounded(&b""[..], MAX_STYLES_XML_BYTES + 1).unwrap_err();
    assert_ours(declared, "declared size");
    let head = br#"<styleSheet><cellXfs count="1"><xf numFmtId="14"/></cellXfs>"#;
    let tail = b"</styleSheet>";
    let mut xml = head.to_vec();
    xml.resize(MAX_STYLES_XML_BYTES as usize + 1 - tail.len(), b' ');
    xml.extend_from_slice(tail);
    let streamed = read_styles_bounded(&xml[..], 0).unwrap_err();
    assert_ours(streamed, "exceeds limit");
}

#[test]
fn a_text_table_past_its_limit_is_tagged_as_ours() {
    let declared = read_shared_strings_bounded(&b""[..], 2048, 1024)
        .err()
        .unwrap();
    assert_ours(declared, "is allowed for a file this size");
    let tail = std::io::repeat(b' ').take(2048);
    let streamed = read_shared_strings_bounded(tail, 0, 1024).err().unwrap();
    assert_ours(streamed, "larger than the");
}

#[test]
fn a_text_table_with_too_many_entries_or_one_huge_entry_is_tagged_as_ours() {
    let entries = format!("<sst>{}</sst>", "<si></si>".repeat(4_194_305));
    let many = read_shared_strings_bounded(entries.as_bytes(), 0, 1 << 40)
        .err()
        .unwrap();
    assert_ours(many, "offset index exceeds");
    let huge = format!(
        "<sst><si><t>{}</t></si></sst>",
        "a".repeat(16 * 1024 * 1024 + 1)
    );
    let one = read_shared_strings_bounded(huge.as_bytes(), 0, 1 << 40)
        .err()
        .unwrap();
    assert_ours(one, "shared string entry 0 exceeds");
}
