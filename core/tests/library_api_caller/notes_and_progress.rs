use std::path::{Path, PathBuf};

use iqleb_core::{
    convert, convert_to_writer, ConvertOptions, ConvertReport, IqlebError, NoteKind, OutputFormat,
    Progress,
};

use super::support::{options, write_input};

fn many_rows(dir: &Path) -> PathBuf {
    let mut csv = String::from("id,name\n");
    for id in 0..50_000 {
        csv.push_str(&format!("{id},row-{id}\n"));
    }
    write_input(dir, "rows.csv", csv.as_bytes())
}

fn assert_progress_is_coherent(seen: &[Progress], report: &ConvertReport) {
    let last = seen.last().expect("no progress was reported");
    assert_eq!(last.rows, report.rows);
    assert!(seen.windows(2).all(|pair| pair[0].rows <= pair[1].rows));
    let fractions: Vec<f64> = seen.iter().filter_map(Progress::fraction).collect();
    assert!(!fractions.is_empty());
    assert!(fractions.iter().all(|f| (0.0..=1.0).contains(f)));
    assert!(fractions.windows(2).all(|pair| pair[0] <= pair[1]));
    assert_eq!(fractions.last(), Some(&1.0));
}

fn loss_case(dir: &Path) -> [(PathBuf, OutputFormat, NoteKind); 2] {
    let mut pam =
        b"P7\nWIDTH 2\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n".to_vec();
    pam.extend_from_slice(&[255, 0, 0, 0, 0, 0, 255, 128]);
    [
        (
            write_input(dir, "clear.pam", &pam),
            OutputFormat::Jpeg,
            NoteKind::TransparencyFlattened,
        ),
        (
            write_input(dir, "big.csv", b"big\n0.1234567890123456789\n"),
            OutputFormat::Xlsx,
            NoteKind::DecimalPrecision,
        ),
    ]
}

#[test]
fn file_conversion_progress_only_moves_forward_and_ends_complete() {
    let dir = tempfile::tempdir().unwrap();
    let input = many_rows(dir.path());

    for to in [OutputFormat::Parquet, OutputFormat::Jsonl] {
        let mut seen = Vec::new();
        let output = dir.path().join(format!("out.{}", to.extension()));
        let report = convert(&input, &output, &options(to), |p| seen.push(p)).unwrap();

        assert_eq!(report.rows, 50_000);
        assert_progress_is_coherent(&seen, &report);
    }
}

#[test]
fn writer_conversion_progress_only_moves_forward_and_ends_complete() {
    let dir = tempfile::tempdir().unwrap();
    let input = many_rows(dir.path());
    let mut seen = Vec::new();

    let report = convert_to_writer(
        &input,
        &options(OutputFormat::Jsonl),
        std::io::sink(),
        |p| seen.push(p),
    )
    .unwrap();

    assert_progress_is_coherent(&seen, &report);
}

#[test]
fn page_progress_exposes_its_counts_and_fraction() {
    let progress = Progress::pages(3, 12);

    assert_eq!(progress.page_counts(), Some((3, 12)));
    assert_eq!(progress.fraction(), Some(0.25));
}

#[test]
fn a_lossless_conversion_carries_no_loss_notes() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "a.csv", b"a\n1\n");
    let strict = ConvertOptions {
        fail_on_loss: true,
        ..options(OutputFormat::Parquet)
    };

    let report = convert(&input, &dir.path().join("a.parquet"), &strict, |_| {}).unwrap();

    assert!(report.note_details.iter().all(|note| !note.kind.is_loss()));
}

#[test]
fn a_structural_note_is_not_a_loss_and_names_the_affected_column() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_input(dir.path(), "blank.jsonl", b"{\"column_2\":1,\"\":2}\n");

    let report = convert(
        &input,
        &dir.path().join("blank.tsv"),
        &options(OutputFormat::Tsv),
        |_| {},
    )
    .unwrap();

    let note = report
        .note_details
        .iter()
        .find(|note| note.kind == NoteKind::BlankHeaderRenamed)
        .unwrap();
    assert!(!note.kind.is_loss());
    assert_eq!(note.columns, ["column_3"]);
    assert!(!report.notes.is_empty());
}

#[test]
fn lossy_conversions_report_a_classified_note_with_readable_text() {
    let dir = tempfile::tempdir().unwrap();

    for (input, to, kind) in loss_case(dir.path()) {
        let output = input.with_extension(to.extension());
        let report = convert(&input, &output, &options(to), |_| {}).unwrap();

        assert!(
            report.note_details.iter().any(|note| note.kind == kind),
            "{kind:?}: {:?}",
            report.note_details
        );
        assert!(kind.is_loss());
        assert!(!kind.code().is_empty());
        assert!(!report.notes.is_empty());
        assert!(report.notes.iter().all(|note| !note.trim().is_empty()));
    }
}

#[test]
fn fail_on_loss_turns_a_loss_note_into_an_error_and_leaves_no_output() {
    let dir = tempfile::tempdir().unwrap();

    for (input, to, kind) in loss_case(dir.path()) {
        let output = input.with_extension(to.extension());
        let strict = ConvertOptions {
            fail_on_loss: true,
            ..options(to)
        };

        let error = convert(&input, &output, &strict, |_| {}).unwrap_err();

        assert!(
            matches!(error, IqlebError::FidelityLoss { .. }),
            "{kind:?}: {error:?}"
        );
        assert!(!output.exists(), "{kind:?}");
    }
}
