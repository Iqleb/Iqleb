use iqleb_core::{
    convert, convert_to_writer, inspect_with, ColumnType, ConvertOptions, CsvOptions, NoteDetail,
    NoteKind, OutputFormat,
};

struct Case {
    name: &'static str,
    bytes: &'static [u8],
    comment: Option<u8>,
    quote: Option<u8>,
    escape: Option<u8>,
    has_header: bool,
    column: &'static str,
    line: u64,
}

const fn case(name: &'static str, bytes: &'static [u8], line: u64) -> Case {
    Case {
        name,
        bytes,
        comment: None,
        quote: None,
        escape: None,
        has_header: true,
        column: "q",
        line,
    }
}

const CASES: [Case; 18] = [
    case("blank line above", b"a,q\n1,1\n\n2,bad\n", 4),
    Case {
        comment: Some(b'#'),
        ..case("comment line above", b"# c\na,q\n1,1\n# c2\n2,bad\n", 5)
    },
    case("quoted line break above", b"a,q\n\"x\ny\nz\",1\nw,bad\n", 5),
    case("first data row", b"a,q\n1,bad\n", 2),
    case("CRLF endings", b"a,q\r\n1,1\r\n\r\n2,bad\r\n", 4),
    case("CR endings", b"a,q\r1,1\r\r2,bad\r", 4),
    case("sep directive is a line", b"sep=,\na,q\n1,1\n\n2,bad\n", 5),
    case("BOM is not a line", b"\xEF\xBB\xBFa,q\n1,1\n\n2,bad\n", 4),
    Case {
        has_header: false,
        column: "column_2",
        ..case("no header", b"1,1\n\n2,bad\n", 3)
    },
    case("plain file", b"a,q\n1,1\n2,bad\n", 3),
    case("doubled quote", b"a,q\n\"x\"\"\ny\",1\n2,bad\n", 4),
    Case {
        escape: Some(b'\\'),
        ..case("escape character", b"a,q\n\"x\\\"\ny\",1\n2,bad\n", 4)
    },
    Case {
        quote: Some(b'\''),
        ..case("custom quote", b"a,q\n'x\ny',1\n2,bad\n", 4)
    },
    case("literal quote", b"a,q\nx\"y,1\n\"q\nr\",2\n3,bad\n", 5),
    Case {
        comment: Some(b'#'),
        ..case("comment mark in a record", b"a,q\n1,1\na#,2\n3,bad\n", 4)
    },
    Case {
        comment: Some(b'#'),
        ..case("delimiter in a comment", b"# a,\"b\na,q\n1,1\n2,bad\n", 4)
    },
    case("later field", b"a,q,c\n1,1,\"x\ny\"\n2,bad,3\n", 4),
    case(
        "directive delimiter",
        b"sep=;\na;q;c\n1;1;\"x\ny\"\n2;bad;3\n",
        5,
    ),
];

fn options(case: &Case) -> ConvertOptions {
    ConvertOptions {
        to: OutputFormat::Jsonl,
        csv: CsvOptions {
            comment: case.comment,
            quote: case.quote,
            escape: case.escape,
            has_header: case.has_header,
            column_types: vec![(case.column.to_owned(), ColumnType::Int64)],
            ..Default::default()
        },
        ..Default::default()
    }
}

fn fallback(details: &[NoteDetail]) -> &NoteDetail {
    details
        .iter()
        .find(|d| d.kind == NoteKind::DeclaredTypeFallback)
        .unwrap()
}

fn check(case: &Case, details: &[NoteDetail], notes: &[String], route: &str) {
    let found = fallback(details);
    assert_eq!(found.count, Some(case.line), "{} {route}", case.name);
    let at = format!("a value at line {} does not fit", case.line);
    assert!(
        notes.iter().any(|n| n.contains(&at)),
        "{} {route}: {notes:?}",
        case.name
    );
}

fn run_case(case: &Case) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    std::fs::write(&input, case.bytes).unwrap();
    let options = options(case);

    let report = convert(&input, &dir.path().join("out.jsonl"), &options, |_| {}).unwrap();
    check(case, &report.note_details, &report.notes, "file");

    let mut sink = Vec::new();
    let report = convert_to_writer(&input, &options, &mut sink, |_| {}).unwrap();
    check(case, &report.note_details, &report.notes, "stream");

    let inspection = inspect_with(&input, None, &options.csv).unwrap();
    check(case, &inspection.note_details, &inspection.notes, "inspect");
}

#[test]
fn a_declared_type_fallback_names_the_physical_line_of_the_bad_value() {
    CASES.iter().for_each(run_case);
}

#[test]
fn value_beyond_the_first_read_buffer() {
    let mut text = String::from("a,q\n");
    for row in 0..5000 {
        text.push_str(&format!("{row},1\n"));
        if row % 7 == 0 {
            text.push('\n');
        }
    }
    text.push_str("5000,bad\n");
    let line = text.lines().count() as u64;
    run_case(&case(
        "large",
        Box::leak(text.into_bytes().into_boxed_slice()),
        line,
    ));
}

#[test]
fn several_columns_falling_back_at_different_rows_each_name_their_own_line() {
    let mut text = String::from("a,c1,c2,c3,c4,c5\n");
    let bad = [(3, 2), (1, 5), (4, 3), (2, 8), (5, 6)];
    for row in 1..=9 {
        text.push('\n');
        let mut cells = vec![row.to_string()];
        for column in 1..=5 {
            let (_, at) = bad[column - 1];
            cells.push(if at == row {
                "bad".into()
            } else {
                "1".to_string()
            });
        }
        text.push_str(&cells.join(","));
        text.push('\n');
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    std::fs::write(&input, &text).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        csv: CsvOptions {
            column_types: (1..=5)
                .map(|c| (format!("c{c}"), ColumnType::Int64))
                .collect(),
            ..Default::default()
        },
        ..Default::default()
    };
    let report = convert(&input, &dir.path().join("out.jsonl"), &options, |_| {}).unwrap();
    let physical = |row: u64| 1 + 2 * row;
    for detail in report
        .note_details
        .iter()
        .filter(|d| d.kind == NoteKind::DeclaredTypeFallback)
    {
        let column: usize = detail.columns[0][1..].parse().unwrap();
        assert_eq!(detail.count, Some(physical(bad[column - 1].1)), "c{column}");
    }
    assert_eq!(
        report
            .note_details
            .iter()
            .filter(|d| d.kind == NoteKind::DeclaredTypeFallback)
            .count(),
        5
    );
}
