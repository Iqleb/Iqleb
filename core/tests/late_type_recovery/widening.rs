use super::support::*;
use crate::common;
use common::write_file;
use iqleb_core::{convert, convert_to_writer, ConvertOptions, CsvOptions, OutputFormat};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[test]
fn csv_widens_only_the_offending_column() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("keep,late\n");
    for i in 0..SAMPLE {
        writeln!(text, "{i},{i}").unwrap();
    }
    writeln!(text, "{SAMPLE},not-a-number").unwrap();
    let input = write_file(dir.path(), "late.csv", text);

    let output = dir.path().join("late.parquet");
    let report = convert(&input, &output, &ConvertOptions::default(), |_| {}).unwrap();

    assert_eq!(report.rows, SAMPLE as u64 + 1);
    assert_eq!(
        report.notes.len(),
        1,
        "one recovery note: {:?}",
        report.notes
    );
    let note = &report.notes[0];
    assert!(note.contains("'late'"), "note names 'late': {note}");
    assert!(
        !note.contains("'keep'"),
        "note must not name 'keep': {note}"
    );

    assert_eq!(
        schema_types(&output),
        vec![
            ("keep".to_string(), "integer".to_string()),
            ("late".to_string(), "string".to_string()),
        ]
    );
}

#[test]
fn csv_recovers_every_offending_column_in_turn() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("a,b,c\n");
    for i in 0..SAMPLE {
        writeln!(text, "{i},{i},{i}").unwrap();
    }
    writeln!(text, "oops,{SAMPLE},{SAMPLE}").unwrap();
    writeln!(text, "{},nope,{}", SAMPLE + 1, SAMPLE + 1).unwrap();
    let input = write_file(dir.path(), "two.csv", text);

    let output = dir.path().join("two.parquet");
    let report = convert(&input, &output, &ConvertOptions::default(), |_| {}).unwrap();

    assert_eq!(report.rows, SAMPLE as u64 + 2);
    assert_eq!(report.notes.len(), 1);
    assert!(report.notes[0].contains("'a'") && report.notes[0].contains("'b'"));
    assert_eq!(
        schema_types(&output),
        vec![
            ("a".to_string(), "string".to_string()),
            ("b".to_string(), "string".to_string()),
            ("c".to_string(), "integer".to_string()),
        ]
    );
}

fn late_na_csv(dir: &Path, name: &str, late: usize) -> PathBuf {
    let mut text = (0..20)
        .map(|c| format!("m{c}"))
        .collect::<Vec<_>>()
        .join(",");
    for i in 0..20_000 {
        let row: Vec<String> = match i {
            _ if i == late => vec!["NA".to_string(); 20],
            _ => (0..20).map(|c| (i * 20 + c).to_string()).collect(),
        };
        write!(text, "\n{}", row.join(",")).unwrap();
    }
    write_file(dir, name, text)
}

#[test]
fn csv_widens_every_column_of_a_late_failing_row_in_one_retry() {
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..20).map(|c| format!("m{c}")).collect();
    let input = late_na_csv(dir.path(), "late_na.csv", 18_000);

    let output = dir.path().join("late_na.parquet");
    let (mut runs, mut last) = (1, 0);
    let report = convert(&input, &output, &ConvertOptions::default(), |p| {
        runs += usize::from(p.rows < last);
        last = p.rows;
    })
    .unwrap();

    assert!(runs <= 2, "{runs} runs");
    let quoted: Vec<String> = names.iter().take(12).map(|n| format!("'{n}'")).collect();
    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
    assert!(
        report.notes[0].starts_with(&format!(
            "Read columns {}, and 8 more as text",
            quoted.join(", ")
        )),
        "{}",
        report.notes[0]
    );
    assert!(schema_types(&output).iter().all(|(_, t)| t == "string"));

    if !inspect_reads_past_the_sample() {
        return;
    }
    let previewed = late_na_csv(dir.path(), "early_na.csv", 12_000);
    let info = iqleb_core::inspect(&previewed, None).unwrap();
    assert_eq!(info.notes, report.notes);
}

fn late_value_inputs(dir: &Path) -> [(PathBuf, &'static str); 3] {
    [
        ("ts.csv", "when", "2024-01-01T00:00:00", "not-a-date"),
        ("date.csv", "d", "2024-01-01", "not-a-date"),
        ("int.csv", "n", "7", "oops"),
    ]
    .map(|(name, column, good, bad)| {
        let mut text = format!("id,{column}\n");
        for i in 0..10_050 {
            let value = if i == 10_020 { bad } else { good };
            writeln!(text, "{i},{value}").unwrap();
        }
        (write_file(dir, name, text), column)
    })
}

#[test]
fn csv_widens_a_late_timestamp_like_a_late_date_or_integer() {
    let dir = tempfile::tempdir().unwrap();
    for (input, column) in late_value_inputs(dir.path()) {
        let output = input.with_extension("parquet");
        let report = convert(&input, &output, &ConvertOptions::default(), |_| {})
            .unwrap_or_else(|e| panic!("convert {}: {e}", input.display()));
        assert_eq!(report.rows, 10_050);
        assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
        assert!(
            report.notes[0].contains(&format!("'{column}'")),
            "{}",
            report.notes[0]
        );
        let widened = vec![
            ("id".to_string(), "integer".to_string()),
            (column.to_string(), "string".to_string()),
        ];
        assert_eq!(schema_types(&output), widened);

        if !inspect_reads_past_the_sample() {
            continue;
        }
        let info = iqleb_core::inspect(&input, None)
            .unwrap_or_else(|e| panic!("inspect {}: {e}", input.display()));
        assert_eq!(common::schema_of(&info), widened);
        assert_eq!(info.notes, report.notes);
    }
}

#[test]
fn a_late_value_streamed_to_a_writer_names_the_line_that_holds_it() {
    let dir = tempfile::tempdir().unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    for (input, column) in late_value_inputs(dir.path()) {
        let err = convert_to_writer(&input, &options, std::io::sink(), |_| {}).unwrap_err();
        assert_eq!(err.kind(), "value-out-of-range", "{err}");
        let message = err.to_string();
        assert!(
            message.starts_with(&format!("Column '{column}' ")),
            "{message}"
        );
        assert!(message.contains(" at line 10022"), "{message}");
    }
}

#[test]
fn all_strings_pre_empts_recovery_with_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("keep,late\n");
    for i in 0..SAMPLE {
        writeln!(text, "{i},{i}").unwrap();
    }
    writeln!(text, "{SAMPLE},not-a-number").unwrap();
    let input = write_file(dir.path(), "late.csv", text);

    let output = dir.path().join("late.parquet");
    let options = ConvertOptions {
        csv: CsvOptions {
            all_strings: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    assert_eq!(report.rows, SAMPLE as u64 + 1);
    assert!(
        report.notes.is_empty(),
        "no recovery note: {:?}",
        report.notes
    );
    assert_eq!(
        schema_types(&output),
        vec![
            ("keep".to_string(), "string".to_string()),
            ("late".to_string(), "string".to_string()),
        ]
    );
}

#[test]
fn recovery_replaces_a_preexisting_output_atomically() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("late\n");
    for i in 0..SAMPLE {
        writeln!(text, "{i}").unwrap();
    }
    writeln!(text, "boom").unwrap();
    let input = write_file(dir.path(), "late.tsv", text);

    let output = write_file(dir.path(), "out.csv", "stale");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    assert_eq!(report.rows, SAMPLE as u64 + 1);
    assert!(!report.notes.is_empty());

    let text = std::fs::read_to_string(&output).unwrap();
    assert!(
        text.starts_with("late\n0\n"),
        "recovered output: {}",
        &text[..20]
    );
    assert!(
        text.trim_end().ends_with("boom"),
        "last value widened to text"
    );
    let debris: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains("iqleb-tmp"))
        .collect();
    assert!(debris.is_empty(), "no temp debris left behind");
}

const SPOOFS: [&str; 3] = [
    "x' for column 0 at line 9",
    "x' for column 7 at line 9",
    "x' as type 'Utf8' for column 0 at line 9. Row data: '",
];

fn spoofed_inputs(dir: &Path, fraction: &str) -> Vec<PathBuf> {
    SPOOFS
        .iter()
        .enumerate()
        .map(|(k, bad)| {
            let mut text = String::from("id,n\n");
            for i in 0..10_050 {
                if i == 10_020 {
                    writeln!(text, "{i},\"{bad}\"").unwrap();
                } else {
                    writeln!(text, "{i},{i}{fraction}").unwrap();
                }
            }
            write_file(dir, &format!("spoof{k}{fraction}.csv"), text)
        })
        .collect()
}

#[test]
fn a_late_value_that_quotes_arrow_wording_still_widens_its_column() {
    let dir = tempfile::tempdir().unwrap();
    let widened = vec![
        ("id".to_string(), "integer".to_string()),
        ("n".to_string(), "string".to_string()),
    ];
    for input in ["", ".5"]
        .into_iter()
        .flat_map(|fraction| spoofed_inputs(dir.path(), fraction))
    {
        let output = input.with_extension("parquet");
        let report = convert(&input, &output, &ConvertOptions::default(), |_| {})
            .unwrap_or_else(|e| panic!("convert {}: {e}", input.display()));
        assert_eq!(report.rows, 10_050);
        assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
        assert!(report.notes[0].contains("'n'"), "{}", report.notes[0]);
        assert_eq!(schema_types(&output), widened);

        if !inspect_reads_past_the_sample() {
            continue;
        }
        let info = iqleb_core::inspect(&input, None)
            .unwrap_or_else(|e| panic!("inspect {}: {e}", input.display()));
        assert_eq!(common::schema_of(&info), widened);
        assert_eq!(info.notes, report.notes);
    }
}

#[test]
fn a_late_value_that_quotes_arrow_wording_streams_to_a_writer_naming_its_line() {
    let dir = tempfile::tempdir().unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    for (k, input) in spoofed_inputs(dir.path(), ".5").into_iter().enumerate() {
        let err = convert_to_writer(&input, &options, std::io::sink(), |_| {}).unwrap_err();
        assert_eq!(err.kind(), "value-out-of-range", "{err}");
        let message = err.to_string();
        assert!(message.starts_with("Column 'n' "), "{message}");
        assert!(
            message.contains(&format!(
                "Cannot parse '{}' as a number at line 10022",
                SPOOFS[k]
            )),
            "{message}"
        );
    }
}
