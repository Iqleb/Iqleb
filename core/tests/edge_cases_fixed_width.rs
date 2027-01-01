use std::sync::Arc;

use iqleb_core::{convert, ConvertOptions, FixedWidths, IqlebError, OutputFormat};

use crate::common::cut_file::assert_cut_is_seen;

fn convert_with_widths(bytes: &[u8], widths: &str) -> Result<u64, IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("case.fwf");
    std::fs::write(&input, bytes).unwrap();
    let output = dir.path().join("converted.csv");
    let mut options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    options.csv.fixed_widths = Some(Arc::new(FixedWidths::parse(widths).unwrap()));
    let converted = convert(&input, &output, &options, |_| {}).map(|report| report.rows);
    let files = std::fs::read_dir(dir.path()).unwrap().count();
    assert_eq!(files, 1 + usize::from(converted.is_ok()), "stray file");
    if let Err(error) = &converted {
        assert!(!error.to_string().contains("panic"), "{error}");
    }
    converted
}

#[test]
fn a_whole_file_converts_its_data_row() {
    assert_eq!(convert_with_widths(b"aaabbb\n111222\n", "3,3").unwrap(), 1);
}

#[test]
fn an_empty_file_is_refused() {
    assert!(convert_with_widths(b"", "3,3").is_err());
}

#[test]
fn every_truncation_is_refused_or_allowed_by_a_cut_rule() {
    let whole = b"aaabbb\n111222\n";
    for length in 0..whole.len() {
        let refused = convert_with_widths(&whole[..length], "3,3").is_err();
        assert_cut_is_seen("fwf", whole, length, refused);
    }
}

#[test]
fn text_traps_return_a_clean_result() {
    let hostile: [&[u8]; 9] = [
        b"\n\n\n",
        b"      \n      \n",
        b"\xef\xbb\xbfaaabbb\r\n111222\r\n",
        b"aaabbb\r111222\r",
        b"aaabbb\n1\0\x00222\n",
        b"aaabbb\n\x80\x80\x80\x80\x80\x80\n",
        b"aaabbb\n1\n",
        b"\xff\xfea\0",
        b"aaabbb\n\"\",\"\n",
    ];
    for bytes in hostile {
        let _ = convert_with_widths(bytes, "3,3");
    }
}

#[test]
fn invalid_utf8_is_refused() {
    assert!(convert_with_widths(b"aaabbb\n11\xff222\n", "3,3").is_err());
}

#[test]
fn a_very_long_line_returns_a_clean_result() {
    let mut bytes = b"aaabbb\n".to_vec();
    bytes.extend(std::iter::repeat_n(b'x', 1 << 17));
    let _ = convert_with_widths(&bytes, "3,3");
}

#[test]
fn layouts_far_wider_than_the_data_return_a_clean_result() {
    for widths in ["1048576", "1-1,1048576-1048576", "1,1,1,1,1,1,1,1"] {
        let _ = convert_with_widths(b"ab\ncd\n", widths);
    }
}

#[test]
fn damaged_layouts_are_refused_before_reading() {
    for widths in [
        "",
        "0",
        "-1",
        "a",
        "3,,3",
        "5-1",
        "0-3",
        "1-3,2-4",
        "4294967295",
        "99999999999999999999",
    ] {
        assert!(FixedWidths::parse(widths).is_err(), "{widths}");
    }
}
