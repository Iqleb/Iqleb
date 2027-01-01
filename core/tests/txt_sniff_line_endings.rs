use iqleb_core::{refine_format, txt_looks_non_tabular, CsvOptions, InputFormat};

fn classify(name: &str, bytes: &[u8]) -> (InputFormat, bool) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    let csv = CsvOptions::default();
    (
        refine_format(&path, InputFormat::Txt, &csv).unwrap(),
        txt_looks_non_tabular(&path, &csv).unwrap(),
    )
}

fn endings(text: &str) -> [String; 3] {
    [
        text.to_string(),
        text.replace('\n', "\r\n"),
        text.replace('\n', "\r"),
    ]
}

#[test]
fn prose_is_a_document_whatever_the_line_ending() {
    for text in endings("Hello, world\nno comma here\nthird line\n") {
        assert_eq!(
            classify("p.txt", text.as_bytes()),
            (InputFormat::PlainText, true)
        );
    }
}

#[test]
fn a_table_is_delimited_whatever_the_line_ending() {
    for text in endings("a,b\n1,2\n3,4\n") {
        assert_eq!(
            classify("t.txt", text.as_bytes()),
            (InputFormat::Txt, false)
        );
    }
}

#[test]
fn a_ragged_cr_table_is_a_document_like_its_lf_form() {
    for text in endings("a,b\n1,2\nthree\n") {
        assert_eq!(
            classify("r.txt", text.as_bytes()),
            (InputFormat::PlainText, true)
        );
    }
}

#[test]
fn mixed_endings_classify_like_all_lf() {
    assert_eq!(
        classify("m.txt", b"Hello, world\r\nno comma\rthird line\n"),
        (InputFormat::PlainText, true)
    );
    assert_eq!(
        classify("m.txt", b"a,b\r\n1,2\r3,4\n"),
        (InputFormat::Txt, false)
    );
}

#[test]
fn a_quoted_field_may_hold_a_cr_or_crlf() {
    assert_eq!(
        classify("q.txt", b"id;note\r1;\"a\rb\"\r2;\"c\r\nd\"\r"),
        (InputFormat::Txt, false)
    );
}

#[test]
fn comment_lines_end_at_a_cr() {
    let csv = CsvOptions {
        comment: Some(b'#'),
        ..Default::default()
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.txt");
    std::fs::write(&path, b"# note, x\ra\tb\r1\t2\r").unwrap();
    assert_eq!(
        refine_format(&path, InputFormat::Txt, &csv).unwrap(),
        InputFormat::Txt
    );
}

#[test]
fn only_the_opening_records_are_judged_with_cr_endings() {
    let mut text = String::new();
    for i in 0..10 {
        text.push_str(&format!("{i},{i}\r"));
    }
    text.push_str("closing prose\r");
    assert_eq!(
        classify("l.txt", text.as_bytes()),
        (InputFormat::Txt, false)
    );
}

#[test]
fn a_record_longer_than_the_read_buffer_stays_one_record() {
    let long = "x".repeat(100_000);
    for end in ["\n", "\r\n", "\r"] {
        let table = format!("a,b{end}1,{long}{end}");
        assert_eq!(
            classify("w.txt", table.as_bytes()),
            (InputFormat::Txt, false)
        );
    }
}

#[test]
fn an_unterminated_last_record_longer_than_the_read_buffer_is_judged() {
    let long = "x".repeat(100_000);
    for end in ["\n", "\r"] {
        let text = format!("a,b{end}c{long}");
        assert_eq!(
            classify("u.txt", text.as_bytes()),
            (InputFormat::PlainText, true)
        );
    }
}
