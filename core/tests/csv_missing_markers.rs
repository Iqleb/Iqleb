use flate2::write::GzEncoder;
use flate2::Compression;
use iqleb_core::{
    convert, inspect_with, ConvertOptions, CsvOptions, NoteDetail, OutputFormat, UiType,
};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static ENVIRONMENT: Mutex<()> = Mutex::new(());

const MARKERS: [&str; 9] = [
    "NA", "N/A", "n/a", "NULL", "null", "#N/A", "#NA", "#N/A N/A", "1.#QNAN",
];

struct Run {
    bytes: Vec<u8>,
    notes: Vec<String>,
    details: Vec<NoteDetail>,
}

fn run(input: &Path, to: OutputFormat, csv: CsvOptions, min_bytes: &str) -> Run {
    let _guard = ENVIRONMENT.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("IQLEB_TEXT_PARALLEL_MIN_BYTES", min_bytes);
    std::env::set_var("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", "4096");
    std::env::set_var("IQLEB_TEXT_PARALLEL_JOBS", "4");
    let output = input.with_extension(format!("{min_bytes}.out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        csv,
        ..Default::default()
    };
    let report = convert(input, &output, &options, |_| {}).unwrap();
    Run {
        bytes: std::fs::read(output).unwrap(),
        notes: report.notes,
        details: report.note_details,
    }
}

fn converted(input: &Path) -> Run {
    run(
        input,
        OutputFormat::Jsonl,
        CsvOptions::default(),
        "999999999999",
    )
}

fn inspected(input: &Path) -> (Vec<String>, Vec<NoteDetail>, Vec<UiType>) {
    let info = inspect_with(input, None, &CsvOptions::default()).unwrap();
    let types = info.columns.iter().map(|c| c.ui_type).collect();
    (info.notes, info.note_details, types)
}

fn kinds(details: &[NoteDetail]) -> Vec<String> {
    details.iter().map(|d| format!("{:?}", d.kind)).collect()
}

fn write(dir: &Path, name: &str, content: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, content).unwrap();
    path
}

fn score_file(dir: &Path, name: &str, cells: &[&str]) -> PathBuf {
    let mut text = String::from("id,score\n");
    for (i, cell) in cells.iter().enumerate() {
        writeln!(text, "{},{cell}", i + 1).unwrap();
    }
    write(dir, name, &text)
}

fn assert_marker_note(notes: &[String], details: &[NoteDetail], column: &str, markers: &[&str]) {
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(kinds(details), ["MissingMarkersAsText"], "{details:?}");
    assert_eq!(details[0].columns, [column]);
    assert!(
        notes[0].contains(&format!("column '{column}'")),
        "{notes:?}"
    );
    assert!(notes[0].contains("as text"), "{notes:?}");
    assert!(notes[0].contains("missing-value"), "{notes:?}");
    for marker in markers {
        assert!(
            notes[0].contains(&format!("'{marker}'")),
            "{marker}: {notes:?}"
        );
    }
}

#[test]
fn the_issue_file_names_the_column_and_the_marker_and_keeps_the_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = score_file(dir.path(), "na.csv", &["3.5", "NA", "4.25"]);

    let (notes, details, types) = inspected(&input);
    assert_eq!(types, [UiType::Integer, UiType::String]);
    assert_marker_note(&notes, &details, "score", &["NA"]);

    let report = converted(&input);
    assert_marker_note(&report.notes, &report.details, "score", &["NA"]);
    let jsonl = String::from_utf8(report.bytes).unwrap();
    assert!(jsonl.contains(r#""score":"NA""#), "{jsonl}");
    assert!(jsonl.contains(r#""score":"3.5""#), "{jsonl}");
}

#[test]
fn every_listed_marker_gets_a_note_in_a_numeric_column() {
    let dir = tempfile::tempdir().unwrap();
    for (i, marker) in MARKERS.iter().enumerate() {
        let input = score_file(dir.path(), &format!("m{i}.csv"), &["1.5", marker, "2.5"]);
        let (notes, details, types) = inspected(&input);
        assert_eq!(types[1], UiType::String, "{marker}");
        assert_marker_note(&notes, &details, "score", &[marker]);
        let report = converted(&input);
        assert_eq!(report.notes, notes, "{marker}");
    }
}

#[test]
fn boolean_date_and_timestamp_columns_get_the_note_too() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        ["true", "NULL", "false"],
        ["2024-01-02", "NULL", "2024-03-04"],
        ["2024-01-02T03:04:05", "NULL", "2024-03-04T05:06:07"],
    ];
    for (i, cells) in cases.iter().enumerate() {
        let input = score_file(dir.path(), &format!("t{i}.csv"), cells);
        let (notes, details, types) = inspected(&input);
        assert_eq!(types[1], UiType::String, "{cells:?}");
        assert_marker_note(&notes, &details, "score", &["NULL"]);
    }
}

#[test]
fn only_five_distinct_markers_are_listed_in_first_seen_order() {
    let dir = tempfile::tempdir().unwrap();
    let input = score_file(
        dir.path(),
        "six.csv",
        &["1", "NA", "N/A", "NA", "n/a", "NULL", "null", "#N/A", "2"],
    );
    let (notes, _, _) = inspected(&input);
    let note = &notes[0];
    let positions: Vec<usize> = ["'NA'", "'N/A'", "'n/a'", "'NULL'", "'null'"]
        .iter()
        .map(|m| note.find(m).unwrap_or_else(|| panic!("{m}: {note}")))
        .collect();
    assert!(positions.windows(2).all(|w| w[0] < w[1]), "{note}");
    assert!(!note.contains("'#N/A'"), "{note}");
}

#[test]
fn a_column_of_only_markers_stays_text_without_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = score_file(dir.path(), "all.csv", &["NA", "NA", "NULL"]);
    let (notes, details, types) = inspected(&input);
    assert_eq!(types[1], UiType::String);
    assert!(notes.is_empty() && details.is_empty(), "{notes:?}");
    assert!(converted(&input).notes.is_empty());
}

#[test]
fn a_text_column_that_holds_na_among_words_has_no_note() {
    let dir = tempfile::tempdir().unwrap();
    for cells in [["NA", "abc"], ["abc", "NA"], ["NA", "1.5x"]] {
        let input = score_file(dir.path(), "words.csv", &cells);
        let (notes, details, types) = inspected(&input);
        assert_eq!(types[1], UiType::String);
        assert!(
            notes.is_empty() && details.is_empty(),
            "{cells:?} {notes:?}"
        );
        assert!(converted(&input).notes.is_empty());
    }
}

#[test]
fn nan_and_infinity_stay_floats_without_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = score_file(
        dir.path(),
        "nan.csv",
        &["1.5", "NaN", "nan", "inf", "-inf", "-nan", "-NaN"],
    );
    let (notes, details, types) = inspected(&input);
    assert_eq!(types[1], UiType::Float);
    assert!(notes.is_empty() && details.is_empty(), "{notes:?}");
    let report = run(
        &input,
        OutputFormat::Parquet,
        CsvOptions::default(),
        "999999999999",
    );
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn all_strings_infers_nothing_and_adds_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = score_file(dir.path(), "na.csv", &["3.5", "NA", "4.25"]);
    let csv = CsvOptions {
        all_strings: true,
        ..Default::default()
    };
    let info = inspect_with(&input, None, &csv).unwrap();
    assert!(info.notes.is_empty(), "{:?}", info.notes);
    let report = run(&input, OutputFormat::Jsonl, csv, "999999999999");
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn each_affected_column_gets_its_own_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(
        dir.path(),
        "two.csv",
        "a,b,c,d\n1,x,1.5,2\nNA,y,N/A,3\n3,z,2.5,4\n",
    );
    let (notes, details, _) = inspected(&input);
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert_eq!(details[0].columns, ["a"]);
    assert_eq!(details[1].columns, ["c"]);
    assert_eq!(converted(&input).notes, notes);
}

#[test]
fn tab_and_pipe_delimited_files_get_the_note() {
    let dir = tempfile::tempdir().unwrap();
    for (name, separator) in [("a.tsv", '\t'), ("a.psv", '|')] {
        let text = format!("id{separator}score\n1{separator}1.5\n2{separator}NA\n");
        let input = write(dir.path(), name, &text);
        let (notes, details, _) = inspected(&input);
        assert_marker_note(&notes, &details, "score", &["NA"]);
    }
}

#[test]
fn a_gzip_compressed_file_gets_the_same_note_as_the_plain_one() {
    let dir = tempfile::tempdir().unwrap();
    let plain = score_file(dir.path(), "na.csv", &["3.5", "NA", "4.25"]);
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&std::fs::read(&plain).unwrap()).unwrap();
    let gz = dir.path().join("na.csv.gz");
    std::fs::write(&gz, encoder.finish().unwrap()).unwrap();
    assert_eq!(inspected(&gz).0, inspected(&plain).0);
    assert_eq!(converted(&gz).notes, converted(&plain).notes);
    assert_eq!(converted(&gz).notes.len(), 1);
}

fn large_file(dir: &Path) -> PathBuf {
    let mut text = String::from("id,score,label,when\n");
    for i in 0..6000 {
        let score = if i == 17 || i == 4000 { "NA" } else { "1.25" };
        let when = if i == 9 { "NULL" } else { "2024-01-02" };
        writeln!(text, "{i},{score},w{i},{when}").unwrap();
    }
    write(dir, "large.csv", &text)
}

#[test]
fn the_parallel_and_sequential_readers_report_the_same_notes_and_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let input = large_file(dir.path());
    for to in [OutputFormat::Jsonl, OutputFormat::Parquet] {
        let parallel = run(&input, to, CsvOptions::default(), "1");
        let sequential = run(&input, to, CsvOptions::default(), "999999999999");
        assert_eq!(parallel.notes.len(), 2, "{:?}", parallel.notes);
        assert_eq!(parallel.notes, sequential.notes);
        assert_eq!(parallel.details, sequential.details);
        assert!(parallel.bytes == sequential.bytes, "{}", to.extension());
    }
}

#[test]
fn a_marker_after_the_inference_sample_yields_one_note_naming_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("keep,late\n");
    for i in 0..10_000 {
        writeln!(text, "{i},{i}.5").unwrap();
    }
    writeln!(text, "10000,NA").unwrap();
    let input = write(dir.path(), "late.csv", &text);
    for min_bytes in ["1", "999999999999"] {
        let report = run(
            &input,
            OutputFormat::Parquet,
            CsvOptions::default(),
            min_bytes,
        );
        assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
        assert_eq!(
            kinds(&report.details),
            ["TypeRecovery"],
            "{:?}",
            report.details
        );
        assert!(report.notes[0].contains("'late'"), "{:?}", report.notes);
        assert!(
            report.notes[0].contains("'NA' in column 'late'"),
            "{:?}",
            report.notes
        );
        assert!(
            report.notes[0].contains("Missing-value markers"),
            "{:?}",
            report.notes
        );
    }
}

#[test]
fn a_late_word_is_not_called_a_marker() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("keep,late\n");
    for i in 0..10_000 {
        writeln!(text, "{i},{i}.5").unwrap();
    }
    writeln!(text, "10000,word").unwrap();
    let input = write(dir.path(), "late.csv", &text);
    let report = converted(&input);
    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
    assert!(
        !report.notes[0].contains("issing-value"),
        "{:?}",
        report.notes
    );
}

#[test]
fn a_marker_in_the_sample_after_row_one_still_counts() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("id,score\n");
    for i in 0..9_000 {
        writeln!(text, "{i},{i}.5").unwrap();
    }
    writeln!(text, "9000,N/A").unwrap();
    let input = write(dir.path(), "deep.csv", &text);
    let (notes, details, _) = inspected(&input);
    assert_marker_note(&notes, &details, "score", &["N/A"]);
}

#[test]
fn marker_spellings_are_matched_exactly_and_in_their_letter_case() {
    let dir = tempfile::tempdir().unwrap();
    for spelling in ["Na", "na", "nULL", "Null", "N/a", "#n/a", "NA "] {
        let input = score_file(dir.path(), "case.csv", &["1.5", spelling, "2.5"]);
        let (notes, details, types) = inspected(&input);
        assert_eq!(types[1], UiType::String, "{spelling}");
        assert!(
            notes.is_empty() && details.is_empty(),
            "{spelling}: {notes:?}"
        );
    }
}

#[test]
fn non_finite_floats_beside_a_marker_are_values_not_markers() {
    let dir = tempfile::tempdir().unwrap();
    let input = score_file(dir.path(), "mix.csv", &["1.5", "NaN", "inf", "-nan", "NA"]);
    let (notes, details, _) = inspected(&input);
    assert_marker_note(&notes, &details, "score", &["NA"]);
    for spelling in ["'NaN'", "'inf'", "'-nan'"] {
        assert!(!notes[0].contains(spelling), "{spelling}: {notes:?}");
    }
}

fn wide_file(dir: &Path, columns: usize, affected: usize) -> PathBuf {
    let header: Vec<String> = (0..columns).map(|c| format!("c{c}")).collect();
    let mut text = header.join(",");
    text.push('\n');
    for row in 0..30 {
        let cells: Vec<String> = (0..columns)
            .map(|c| {
                if row == 2 && c < affected {
                    "NA".into()
                } else {
                    row.to_string()
                }
            })
            .collect();
        text.push_str(&cells.join(","));
        text.push('\n');
    }
    write(dir, "wide.csv", &text)
}

#[test]
fn per_column_notes_stop_at_five_and_a_summary_counts_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    for (columns, affected, notes, summary) in [
        (5, 5, 5, None),
        (6, 6, 6, Some(1)),
        (1000, 1000, 6, Some(995)),
        (8, 3, 3, None),
    ] {
        let input = wide_file(dir.path(), columns, affected);
        let (listed, details, _) = inspected(&input);
        assert_eq!(listed.len(), notes, "{columns}/{affected}");
        assert!(details
            .iter()
            .all(|d| format!("{:?}", d.kind) == "MissingMarkersAsText"));
        for (i, detail) in details.iter().take(5.min(affected)).enumerate() {
            assert_eq!(detail.columns, [format!("c{i}")]);
        }
        match summary {
            Some(count) => {
                let last = details.last().unwrap();
                assert_eq!(last.count, Some(count as u64));
                assert_eq!(last.columns.len(), count);
                assert_eq!(last.columns[0], "c5");
                assert!(listed.last().unwrap().contains("more column"), "{listed:?}");
                assert!(listed.last().unwrap().contains("'c5', 'c6'") || count == 1);
            }
            None => assert!(!listed.last().unwrap().contains("more column")),
        }
        assert_eq!(converted(&input).notes, listed);
    }
}

#[test]
fn five_thousand_affected_columns_stay_under_five_kilobytes_of_notes() {
    let dir = tempfile::tempdir().unwrap();
    let input = wide_file(dir.path(), 5000, 5000);
    let (notes, _, _) = inspected(&input);
    assert!(
        notes.iter().map(String::len).sum::<usize>() < 5 * 1024,
        "{}",
        notes.len()
    );
}

#[test]
fn space_padded_unquoted_numbers_still_count_and_quoted_padding_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let unquoted = write(dir.path(), "u.csv", "id,score\n1, 5\n2,NA\n3, 7\n");
    let (notes, details, types) = inspected(&unquoted);
    assert_eq!(types[1], UiType::String);
    assert_marker_note(&notes, &details, "score", &["NA"]);
    let quoted = write(dir.path(), "q.csv", "id,score\n1,\" 5\"\n2,NA\n3,\" 7\"\n");
    let (notes, details, types) = inspected(&quoted);
    assert_eq!(types[1], UiType::String);
    assert!(notes.is_empty() && details.is_empty(), "{notes:?}");
}

#[test]
fn the_note_counts_one_marker_two_markers_and_more_than_five() {
    let dir = tempfile::tempdir().unwrap();
    let cases: [(&[&str], &str); 4] = [
        (&["NA"], "missing-value marker 'NA', which"),
        (&["NA", "NULL"], "missing-value markers 'NA', 'NULL', which"),
        (
            &["NA", "N/A", "n/a", "NULL", "null"],
            "missing-value markers 'NA', 'N/A', 'n/a', 'NULL', 'null', which",
        ),
        (
            &["NA", "N/A", "n/a", "NULL", "null", "#NA"],
            "missing-value markers 'NA', 'N/A', 'n/a', 'NULL', 'null' and others, which",
        ),
    ];
    for (index, (markers, phrase)) in cases.into_iter().enumerate() {
        let mut cells = vec!["1"];
        cells.extend_from_slice(markers);
        let input = score_file(dir.path(), &format!("count{index}.csv"), &cells);
        let (notes, details, _) = inspected(&input);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains(phrase), "{phrase}: {notes:?}");
        assert_eq!(details[0].count, Some(markers.len().min(5) as u64));
    }
}

#[test]
fn the_note_says_what_the_other_values_are() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        (["1.5", "2"], "numbers"),
        (["true", "false"], "booleans"),
        (["2024-01-02", "2024-02-03"], "dates"),
        (["2024-01-02 03:04:05", "2024-02-03 04:05:06"], "timestamps"),
    ];
    for ([first, second], rest) in cases {
        let input = score_file(dir.path(), &format!("{rest}.csv"), &[first, "NA", second]);
        let (notes, _, _) = inspected(&input);
        assert_eq!(notes.len(), 1, "{rest}: {notes:?}");
        assert!(
            notes[0].contains(&format!("its other values are {rest}, but")),
            "{notes:?}"
        );
    }
}
