use crate::common::write_file;
use iqleb_core::{inspect, refine_format, CsvOptions, Family, InputFormat};

const LISTS: [(&str, &str); 7] = [
    ("ids", "id\nA100\nA101\nA102\n"),
    ("numbers", "n\n1\n2.5\n-3\n"),
    ("dates", "day\n2024-01-01\n2024-01-02\n"),
    ("words", "word\nalpha\nbeta\n"),
    ("one_line", "name\n"),
    ("padded", "  id  \n  A1  \n\n  A2\n"),
    ("quoted", "\"a b\"\n\" 1\"\n\"x,y\"\n"),
];

const PROSE: [(&str, &str); 6] = [
    ("memo", "Dear team\nThe quarterly meeting moved to Monday\n"),
    ("sentence", "Hello world.\n"),
    ("mixed", "id\nA100\nsee you soon\n"),
    ("ragged", "a,b\n1,2\nthree\n"),
    ("tabbed", "word\nfoo\tbar\n"),
    ("timestamps", "when\n2024-01-01 10:00\n"),
];

#[test]
fn a_delimiter_less_list_of_single_words_inspects_as_a_one_column_table() {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in LISTS {
        let path = write_file(dir.path(), &format!("{name}.txt"), text);
        let info = inspect(&path, None).unwrap();
        assert_eq!(info.family, Family::Tabular, "{name}");
        assert_eq!(info.format, InputFormat::Txt, "{name}");
        assert_eq!(info.columns.len(), 1, "{name}");
        assert!(info.looks_non_tabular, "{name}");
    }
}

#[test]
fn a_delimiter_less_list_reports_its_header_and_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "ids.txt", LISTS[0].1);
    let info = inspect(&path, None).unwrap();
    assert_eq!(info.columns[0].name, "id");
    assert_eq!(info.row_count, Some(3));
}

#[test]
fn text_with_a_space_in_a_line_inspects_as_a_document() {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in PROSE {
        let path = write_file(dir.path(), &format!("{name}.txt"), text);
        let info = inspect(&path, None).unwrap();
        assert_eq!(info.family, Family::Document, "{name}");
        assert_eq!(info.format, InputFormat::PlainText, "{name}");
    }
}

#[test]
fn refine_format_keeps_a_list_tabular_and_turns_prose_into_a_document() {
    let dir = tempfile::tempdir().unwrap();
    let csv = CsvOptions::default();
    for (name, text) in LISTS {
        let path = write_file(dir.path(), &format!("{name}.txt"), text);
        assert_eq!(
            refine_format(&path, InputFormat::Txt, &csv).unwrap(),
            InputFormat::Txt,
            "{name}"
        );
    }
    for (name, text) in PROSE {
        let path = write_file(dir.path(), &format!("{name}.txt"), text);
        assert_eq!(
            refine_format(&path, InputFormat::Txt, &csv).unwrap(),
            InputFormat::PlainText,
            "{name}"
        );
    }
}

#[test]
fn comment_lines_do_not_count_as_prose_and_only_ten_lines_are_judged() {
    let dir = tempfile::tempdir().unwrap();
    let commented = write_file(dir.path(), "commented.txt", "# a note here\nid\nA1\n");
    let csv = CsvOptions {
        comment: Some(b'#'),
        ..Default::default()
    };
    assert_eq!(
        refine_format(&commented, InputFormat::Txt, &csv).unwrap(),
        InputFormat::Txt
    );
    assert_eq!(
        refine_format(&commented, InputFormat::Txt, &CsvOptions::default()).unwrap(),
        InputFormat::PlainText
    );
    let blanks = write_file(
        dir.path(),
        "blanks.txt",
        format!("{}some prose here\n", "\n".repeat(12)),
    );
    assert_eq!(
        refine_format(&blanks, InputFormat::Txt, &CsvOptions::default()).unwrap(),
        InputFormat::PlainText
    );
    let late = format!("{}some prose here\n", "word\n".repeat(10));
    let late = write_file(dir.path(), "late.txt", late);
    assert_eq!(
        refine_format(&late, InputFormat::Txt, &CsvOptions::default()).unwrap(),
        InputFormat::Txt
    );
}

#[test]
fn a_list_in_another_quote_character_stays_a_table() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "single.txt", "'a b'\n'c d'\n");
    let csv = CsvOptions {
        quote: Some(b'\''),
        ..Default::default()
    };
    assert_eq!(
        refine_format(&path, InputFormat::Txt, &csv).unwrap(),
        InputFormat::Txt
    );
}
