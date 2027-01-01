use super::support::{bytes_of, column, old_file, refusal, write, OldFile};

#[test]
fn a_file_that_is_not_stata_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "plain.dta", b"id,name\n1,a\n");
    assert!(refusal(&input).contains("does not start like a Stata data file"));
}

#[test]
fn every_truncation_of_every_layout_is_refused_and_never_panics() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "numbers_114_le.dta",
        "numbers_117_be.dta",
        "labelled_118_le.dta",
        "strl_119_be.dta",
    ] {
        let bytes = bytes_of(name);
        for len in 1..bytes.len() {
            let input = write(dir.path(), "cut.dta", &bytes[..len]);
            let message = refusal(&input);
            assert!(!message.is_empty(), "{name} cut at {len} was accepted");
        }
    }
}

#[test]
fn a_truncated_file_says_it_is_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = bytes_of("numbers_118_le.dta");
    let data = bytes.windows(6).position(|w| w == b"<data>").unwrap();
    let input = write(dir.path(), "cut.dta", &bytes[..data + 20]);
    assert!(refusal(&input).contains("the file is truncated"));
}

#[test]
fn a_flipped_byte_anywhere_is_read_or_refused_and_never_panics() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["numbers_118_le.dta", "strl_117_be.dta"] {
        let bytes = bytes_of(name);
        for at in 0..bytes.len() {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0xff;
            let input = write(dir.path(), "flip.dta", &damaged);
            let _ = super::support::convert_file(&input, iqleb_core::OutputFormat::Csv);
        }
    }
}

#[test]
fn declared_rows_beyond_the_file_are_refused_before_any_allocation() {
    let dir = tempfile::tempdir().unwrap();
    let file = OldFile {
        declared_rows: Some(i32::MAX),
        ..old_file(vec![column(255, "x", "%9.0g", "")], vec![vec![0; 8]])
    };
    let input = write(dir.path(), "huge.dta", &file.bytes());
    assert!(refusal(&input).contains("the file is truncated"));
}

#[test]
fn a_header_declaring_more_variables_than_the_limit_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = bytes_of("numbers_119_le.dta");
    let at = bytes.windows(3).position(|w| w == b"<K>").unwrap() + 3;
    bytes[at..at + 4].copy_from_slice(&200_000u32.to_le_bytes());
    let input = write(dir.path(), "wide.dta", &bytes);
    assert!(refusal(&input).contains("declares 200000 variables; Iqleb reads at most 120000"));
}

#[test]
fn a_file_with_no_variables_has_no_data() {
    let dir = tempfile::tempdir().unwrap();
    let file = old_file(Vec::new(), Vec::new());
    let input = write(dir.path(), "none.dta", &file.bytes());
    assert!(refusal(&input).contains("contains no data"));
}

#[test]
fn invalid_utf8_in_a_current_release_names_the_column_and_row() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = bytes_of("arabic_118_le.dta");
    let at = bytes.windows(2).position(|w| w == "أ".as_bytes()).unwrap();
    bytes[at] = 0xff;
    bytes[at + 1] = 0xff;
    let input = write(dir.path(), "bad.dta", &bytes);
    assert!(refusal(&input).contains("column 'name' holds text that is not valid UTF-8 at row 1"));
}

#[test]
fn a_long_string_pointer_with_no_entry_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = bytes_of("strl_118_le.dta");
    let at = bytes.windows(3).position(|w| w == b"GSO").unwrap();
    bytes[at + 3] = 9;
    let input = write(dir.path(), "dangling.dta", &bytes);
    assert!(refusal(&input).contains("long-string pointer is damaged"));
}
