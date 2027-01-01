use super::*;

fn sniff_str(content: &str) -> TxtSniff {
    sniff(content.as_bytes(), None, &CsvOptions::default()).expect("in-memory sniff cannot fail")
}

#[test]
fn a_sep_directive_is_one_ascii_character_on_its_own_line() {
    let parse = |s: &str| parse_sep_directive(s.as_bytes()).map(|d| (d.delimiter, d.len));
    assert_eq!(parse("sep=;\nx"), Some((b';', 6)));
    assert_eq!(parse("sep=,\r\nx"), Some((b',', 7)));
    assert_eq!(parse("sep=;x\n"), None);
    assert_eq!(parse("sep=;"), None);
    assert_eq!(parse("sep=\"\n"), None);
    assert_eq!(parse("sep=\n\n"), None);
    assert_eq!(parse("SEP=;\n"), None);
}

#[test]
fn a_sep_directive_may_end_in_a_lone_cr() {
    let parse = |s: &str| parse_sep_directive(s.as_bytes()).map(|d| (d.delimiter, d.len));
    assert_eq!(parse("sep=;\ra;b"), Some((b';', 6)));
    assert_eq!(parse("sep=;\r"), Some((b';', 6)));
    assert_eq!(parse("sep=;\r\r"), Some((b';', 6)));
    assert_eq!(parse("sep=;\r\nx"), Some((b';', 7)));
    assert_eq!(parse("sep=;\r\n"), Some((b';', 7)));
    assert_eq!(parse("sep=;\n\n"), Some((b';', 6)));
    assert_eq!(parse("sep=\"\r"), None);
    assert_eq!(parse("sep=\r\r"), None);
    assert_eq!(parse("sep=;x\r"), None);
    assert_eq!(parse("sep=;"), None);
}

#[test]
fn delimited_content_reports_its_delimiter() {
    assert_eq!(sniff_str("a,b\n1,2\n"), TxtSniff::Delimited(b','));
    assert_eq!(sniff_str("a\tb\n1\t2\n"), TxtSniff::Delimited(b'\t'));
    assert_eq!(sniff_str("a;b\n1;2\n"), TxtSniff::Delimited(b';'));
    assert_eq!(sniff_str("a|b\n1|2\n"), TxtSniff::Delimited(b'|'));
}

#[test]
fn most_frequent_qualifying_candidate_wins() {
    assert_eq!(sniff_str("a;b;c,d\n1;2;3,4\n"), TxtSniff::Delimited(b';'));
}

#[test]
fn ties_prefer_the_earlier_candidate() {
    assert_eq!(sniff_str("a,b;c\n1,2;3\n"), TxtSniff::Delimited(b','));
}

#[test]
fn a_preferred_candidate_wins_whenever_it_qualifies() {
    let prefer_comma =
        |content: &str| sniff(content.as_bytes(), Some(b','), &CsvOptions::default()).unwrap();
    assert_eq!(
        prefer_comma("a;b;c,d\n1;2;3,4\n"),
        TxtSniff::Delimited(b',')
    );
    assert_eq!(prefer_comma("a;b;c\n1;2,5;3\n"), TxtSniff::Delimited(b';'));
}

#[test]
fn prose_has_no_consistent_delimiter() {
    assert_eq!(
        sniff_str("Dear diary\ntoday I wrote a file converter\nit was fun\n"),
        TxtSniff::NotDelimited
    );
}

#[test]
fn prose_with_an_occasional_comma_is_still_prose() {
    assert_eq!(
        sniff_str("First line, with a comma\nsecond line without one\n"),
        TxtSniff::NotDelimited
    );
}

#[test]
fn a_single_column_list_is_not_delimited() {
    assert_eq!(sniff_str("alpha\nbeta\ngamma\n"), TxtSniff::NotDelimited);
}

#[test]
fn empty_and_whitespace_only_content_is_empty() {
    assert_eq!(sniff_str(""), TxtSniff::Empty);
    assert_eq!(sniff_str("\n\n   \n\t\n"), TxtSniff::Empty);
}

#[test]
fn blank_lines_between_rows_are_skipped_not_counted() {
    assert_eq!(sniff_str("a,b\n\n1,2\n"), TxtSniff::Delimited(b','));
}

#[test]
fn only_the_first_sample_lines_are_judged() {
    let mut content = String::new();
    for i in 0..SNIFF_LINES {
        content.push_str(&format!("{i},{i}\n"));
    }
    content.push_str("and then a closing paragraph of prose\n");
    assert_eq!(sniff_str(&content), TxtSniff::Delimited(b','));
}

#[test]
fn a_late_prose_line_inside_the_sample_disqualifies() {
    assert_eq!(
        sniff_str("a,b\n1,2\nsuddenly prose\n"),
        TxtSniff::NotDelimited
    );
}

#[test]
fn non_utf8_bytes_do_not_fail_the_sniff() {
    let content = b"caf\xE9;menu\n1;2\n";
    assert_eq!(
        sniff(&content[..], None, &CsvOptions::default()).expect("byte-oriented sniff"),
        TxtSniff::Delimited(b';')
    );
}

#[test]
fn comment_lines_are_skipped_when_a_comment_byte_is_set() {
    let csv = CsvOptions {
        comment: Some(b'#'),
        ..Default::default()
    };
    let content = "# made by a tool\na\tb\n1\t2\n";
    assert_eq!(
        sniff(content.as_bytes(), None, &csv).unwrap(),
        TxtSniff::Delimited(b'\t')
    );
    assert_eq!(sniff_str(content), TxtSniff::NotDelimited);
}

#[test]
fn a_quoted_line_break_stays_inside_one_record() {
    assert_eq!(
        sniff_str("id;note\n1;\"first\nsecond\"\n2;plain\n"),
        TxtSniff::Delimited(b';')
    );
    assert_eq!(
        sniff_str("id;note;n\n1;\"a;b\nc\";3\n"),
        TxtSniff::Delimited(b';')
    );
}

#[test]
fn a_stray_quote_inside_a_field_does_not_open_a_record() {
    assert_eq!(
        sniff_str("a,b\n5\" pipe,3\n1,2\n"),
        TxtSniff::Delimited(b',')
    );
}
