use crate::format::CsvOptions;

use super::header::header_columns;

#[test]
fn an_escape_in_a_leading_comment_line_does_not_change_the_header_columns() {
    let csv = CsvOptions {
        escape: Some(b'\\'),
        comment: Some(b'#'),
        ..Default::default()
    };
    for text in [
        &b"# note\\\na,b\n1,2\n"[..],
        b"# a\\b\na,b\n1,2\n",
        b"# a\\\r\na,b\n1,2\n",
    ] {
        assert_eq!(header_columns(text, &csv, b',').0, 2);
    }
}

#[test]
fn an_escaped_quote_in_a_quoted_header_does_not_end_the_field() {
    let csv = CsvOptions {
        escape: Some(b'\\'),
        ..Default::default()
    };
    let header = b"\"a\\\",b\",c\n1,2\n";
    assert_eq!(header_columns(&header[..], &csv, b',').0, 2);
    assert_eq!(
        header_columns(&header[..], &CsvOptions::default(), b',').0,
        3
    );
}
