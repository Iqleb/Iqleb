use crate::common;

use common::{inspect, write_file};
use iqleb_core::{inspect_with, txt_looks_non_tabular, CsvOptions};

const PROSE: &str = "Dear reader\n\
    this file is a plain note that somebody saved as .txt\n\
    and it has nothing tabular about it\n";

#[test]
fn prose_txt_is_flagged_by_inspect_and_the_direct_check() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "notes.txt", PROSE);

    assert!(txt_looks_non_tabular(&input, &CsvOptions::default()).unwrap());
    let info = inspect(&input);
    assert_eq!(info.format, iqleb_core::InputFormat::PlainText);
    assert_eq!(info.family, iqleb_core::Family::Document);
    assert!(info.document.is_some());
}

#[test]
fn single_column_txt_is_flagged_and_inspected_as_a_table() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "names.txt", "name\nalpha\nbeta\n");
    assert!(txt_looks_non_tabular(&input, &CsvOptions::default()).unwrap());
    let info = inspect(&input);
    assert_eq!(info.format, iqleb_core::InputFormat::Txt);
    assert_eq!(info.family, iqleb_core::Family::Tabular);
    assert_eq!(info.columns.len(), 1);
    assert_eq!(info.row_count, Some(2));
    assert!(info.looks_non_tabular);
}

#[test]
fn delimited_txt_is_not_flagged() {
    let dir = tempfile::tempdir().unwrap();
    for (name, content) in [
        ("comma.txt", "a,b\n1,2\n3,4\n"),
        ("tab.txt", "a\tb\n1\t2\n"),
        ("semicolon.txt", "a;b\n1;2\n"),
        ("pipe.txt", "a|b\n1|2\n"),
    ] {
        let input = write_file(dir.path(), name, content);
        assert!(
            !txt_looks_non_tabular(&input, &CsvOptions::default()).unwrap(),
            "{name}"
        );
        let info = inspect(&input);
        assert!(!info.looks_non_tabular, "{name}");
        assert_eq!(info.columns.len(), 2, "{name}");
    }
}

#[test]
fn the_flag_never_fires_for_non_txt_formats() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "single.csv", "value\n1\n2\n");
    assert!(!txt_looks_non_tabular(&csv, &CsvOptions::default()).unwrap());
    assert!(!inspect(&csv).looks_non_tabular);

    let jsonl = write_file(dir.path(), "rows.jsonl", "{\"a\":1}\n{\"a\":2}\n");
    assert!(!txt_looks_non_tabular(&jsonl, &CsvOptions::default()).unwrap());
    assert!(!inspect(&jsonl).looks_non_tabular);

    let docx = write_file(dir.path(), "letter.docx", PROSE);
    assert!(!txt_looks_non_tabular(&docx, &CsvOptions::default()).unwrap());
}

#[test]
fn an_unsupported_extension_errors_rather_than_guessing() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "notes.unknown-iqleb-format", PROSE);
    assert!(txt_looks_non_tabular(&input, &CsvOptions::default()).is_err());
}

#[test]
fn an_empty_txt_is_not_flagged_so_empty_input_stays_the_error() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "empty.txt", "");
    assert!(!txt_looks_non_tabular(&input, &CsvOptions::default()).unwrap());
}

#[test]
fn a_bom_does_not_hide_the_delimiter() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "bom.txt", "\u{FEFF}a,b\n1,2\n");
    assert!(!txt_looks_non_tabular(&input, &CsvOptions::default()).unwrap());
}

fn dialect_inspection(name: &str, content: &str, csv: CsvOptions) -> iqleb_core::Inspection {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, content);
    inspect_with(&input, None, &csv).unwrap()
}

#[test]
fn comment_lines_do_not_hide_the_delimiter() {
    let csv = CsvOptions {
        comment: Some(b'#'),
        ..Default::default()
    };
    let info = dialect_inspection(
        "comment.txt",
        "# exported by logger v2\nid\tname\tcity\n1\tZoe\tBerlin\n2\tAmi\tParis\n",
        csv,
    );
    assert!(!info.looks_non_tabular);
    assert_eq!(info.columns.len(), 3);
}

#[test]
fn a_quoted_line_break_does_not_hide_the_delimiter() {
    let info = dialect_inspection(
        "multiline.txt",
        "id\tnote\n1\t\"line one\nline two\"\n2\tplain\n",
        CsvOptions::default(),
    );
    assert!(!info.looks_non_tabular);
    assert_eq!(info.columns.len(), 2);
}

#[test]
fn an_explicit_delimiter_skips_the_non_tabular_flag() {
    let csv = CsvOptions {
        delimiter: Some(b'#'),
        ..Default::default()
    };
    let info = dialect_inspection("x.txt", "a#b#c\n1#2#3\n4#5#6\n", csv);
    assert!(!info.looks_non_tabular);
    assert_eq!(info.columns.len(), 3);
}

#[test]
fn a_space_delimiter_is_not_flagged_when_given() {
    let csv = CsvOptions {
        delimiter: Some(b' '),
        ..Default::default()
    };
    let info = dialect_inspection("spaces.txt", "a b c\n1 2 3\n", csv);
    assert!(!info.looks_non_tabular);
    assert_eq!(info.columns.len(), 3);
}

#[test]
fn a_comma_every_line_txt_is_a_document_only_for_a_document_target() {
    use iqleb_core::{refine_format_for, InputFormat, OutputFormat};

    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "note.txt", "Dear Bob,\nBest, Al\n");
    let csv = CsvOptions::default();
    let refine = |to| refine_format_for(&input, InputFormat::Txt, &csv, to).unwrap();

    assert_eq!(refine(None), InputFormat::Txt);
    assert_eq!(refine(Some(OutputFormat::Parquet)), InputFormat::Txt);
    assert_eq!(refine(Some(OutputFormat::Docx)), InputFormat::PlainText);
    assert_eq!(refine(Some(OutputFormat::Markdown)), InputFormat::PlainText);
    assert_eq!(inspect(&input).format, InputFormat::Txt);
}
