use iqleb_core::rich_content::{
    DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticSeverity, FidelityImpact,
};

use super::*;

const FLATTENED: &str =
    "Flattened transparency onto a white background — JPEG can't store transparent pixels.";

fn ok(input: &str, output: &str) -> FileOutcome {
    noted(input, output, &[], Vec::new())
}

fn noted(input: &str, output: &str, notes: &[&str], warnings: Vec<Diagnostic>) -> FileOutcome {
    FileOutcome {
        input: PathBuf::from(input),
        result: Ok(Converted {
            output: PathBuf::from(output),
            notes: notes.iter().map(|note| note.to_string()).collect(),
            warnings,
        }),
    }
}

fn warning(construct: &str, page: Option<u32>, message: &str) -> Diagnostic {
    Diagnostic {
        code: DiagnosticCode::FidelityLoss,
        severity: DiagnosticSeverity::Warning,
        location: DiagnosticLocation {
            page,
            ..DiagnosticLocation::default()
        },
        construct: construct.to_string(),
        action: DiagnosticAction::Flattened,
        fidelity_impact: FidelityImpact::Minor,
        message: message.to_string(),
        reason: None,
    }
}

fn err(input: &str, message: &str) -> FileOutcome {
    FileOutcome {
        input: PathBuf::from(input),
        result: Err(message.to_string()),
    }
}

fn reported(outcomes: &[FileOutcome]) -> (String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    console_report(outcomes, &summarize(outcomes), &mut out, &mut err);
    (
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn summarize_single_success_reuses_the_original_wording() {
    let summary = summarize(&[ok("a.csv", "a.parquet")]);
    assert_eq!(summary.title, "Iqleb");
    assert_eq!(summary.body, "Converted to a.parquet");
    assert!(summary.all_ok);
}

#[test]
fn summarize_single_failure_reuses_the_original_wording() {
    let summary = summarize(&[err("a.csv", "boom")]);
    assert_eq!(summary.title, "Iqleb — conversion failed");
    assert_eq!(summary.body, "boom");
    assert!(!summary.all_ok);
}

#[test]
fn summarize_batch_all_succeeded() {
    let outcomes = vec![
        ok("a.csv", "a.parquet"),
        ok("b.csv", "b.parquet"),
        ok("c.csv", "c.parquet"),
    ];
    let summary = summarize(&outcomes);
    assert_eq!(summary.title, "Iqleb");
    assert_eq!(summary.body, "Converted 3 files");
    assert!(summary.all_ok);
}

#[test]
fn summarize_batch_mixed_results_lists_failures_and_fails_the_batch() {
    let outcomes = vec![
        ok("a.csv", "a.parquet"),
        err("b.csv", "bad header"),
        ok("c.csv", "c.parquet"),
    ];
    let summary = summarize(&outcomes);
    assert_eq!(summary.title, "Iqleb — 2 of 3 converted");
    assert_eq!(summary.body, "Failed: b.csv");
    assert!(!summary.all_ok);
}

#[test]
fn summarize_batch_all_failed() {
    let outcomes = vec![err("a.csv", "bad"), err("b.csv", "bad")];
    let summary = summarize(&outcomes);
    assert_eq!(summary.title, "Iqleb — conversion failed");
    assert_eq!(
        summary.body,
        "All 2 files failed to convert. Failed: a.csv, b.csv"
    );
    assert!(!summary.all_ok);
}

#[test]
fn summarize_batch_caps_the_listed_failures() {
    let outcomes: Vec<FileOutcome> = (0..7).map(|i| err(&format!("f{i}.csv"), "bad")).collect();
    let summary = summarize(&outcomes);
    assert_eq!(
        summary.body,
        "All 7 files failed to convert. Failed: f0.csv, f1.csv, f2.csv, f3.csv, f4.csv, and 2 more"
    );
    assert!(!summary.all_ok);
}

#[test]
fn truncate_middle_keeps_short_names_untouched() {
    assert_eq!(truncate_middle("data.parquet", 48), "data.parquet");
    let exact: String = "x".repeat(48);
    assert_eq!(truncate_middle(&exact, 48), exact);
}

#[test]
fn truncate_middle_caps_length_and_keeps_head_and_tail() {
    let long = format!("{}{}", "a".repeat(60), ".parquet");
    let truncated = truncate_middle(&long, 48);
    assert_eq!(truncated.chars().count(), 48);
    assert!(truncated.starts_with("aaa"));
    assert!(truncated.ends_with(".parquet"), "{truncated}");
    assert!(truncated.contains('…'));
}

#[test]
fn truncate_middle_counts_chars_not_bytes() {
    let long: String = "é".repeat(60);
    let truncated = truncate_middle(&long, 48);
    assert_eq!(truncated.chars().count(), 48);
}

#[test]
fn summarize_truncates_long_names_in_toast_bodies_only() {
    let long_name = format!("{}{}", "z".repeat(80), ".parquet");
    let summary = summarize(&[ok("in.csv", &format!("C:\\data\\{long_name}"))]);
    assert!(
        summary.body.chars().count() <= "Converted to ".len() + MAX_TOAST_NAME_CHARS,
        "toast body kept the full name: {}",
        summary.body
    );
    assert!(summary.body.ends_with(".parquet"));
}

#[test]
fn console_report_prints_full_paths_and_routes_by_outcome() {
    let outcomes = vec![
        ok("C:\\in\\a.csv", "C:\\in\\a.parquet"),
        err("C:\\in\\b.csv", "bad header"),
    ];
    let (out, err) = reported(&outcomes);
    assert_eq!(out, "ok: C:\\in\\a.csv -> C:\\in\\a.parquet\n");
    assert_eq!(
        err,
        "failed: C:\\in\\b.csv: bad header\nIqleb — 1 of 2 converted: Failed: b.csv\n"
    );
}

#[test]
fn console_report_all_ok_goes_entirely_to_stdout() {
    let outcomes = vec![ok("a.csv", "a.parquet")];
    let (out, err) = reported(&outcomes);
    assert_eq!(
        out,
        "ok: a.csv -> a.parquet\nIqleb: Converted to a.parquet\n"
    );
    assert!(err.is_empty());
}

#[test]
fn summarize_single_success_shows_its_only_note_or_warning() {
    let summary = summarize(&[noted("logo.png", "logo.jpg", &[FLATTENED], Vec::new())]);
    assert_eq!(summary.body, format!("Converted to logo.jpg. {FLATTENED}"));
    assert!(summary.all_ok);

    let flattened = warning("document formatting", None, "Headings are flattened.");
    let summary = summarize(&[noted("a.md", "a.txt", &[], vec![flattened])]);
    assert_eq!(summary.body, "Converted to a.txt. Headings are flattened.");
}

#[test]
fn summarize_single_success_counts_several_notes_and_warnings() {
    let notes = ["Converted the first frame.", FLATTENED];
    let summary = summarize(&[noted("a.gif", "a.jpg", &notes, Vec::new())]);
    assert_eq!(summary.body, "Converted to a.jpg with 2 notes");

    let warnings = vec![
        warning("list", None, "Lists."),
        warning("table", None, "Tables."),
    ];
    let summary = summarize(&[noted("a.md", "a.txt", &["Read as UTF-8."], warnings)]);
    assert_eq!(summary.body, "Converted to a.txt with 3 notes");
    assert!(summary.all_ok);
}

#[test]
fn summarize_batch_counts_its_files_with_notes_in_one_summary() {
    let outcomes = vec![
        noted("a.png", "a.jpg", &[FLATTENED], Vec::new()),
        ok("b.png", "b.jpg"),
        noted("c.md", "c.txt", &[], vec![warning("list", None, "Lists.")]),
    ];
    let summary = summarize(&outcomes);
    assert_eq!(summary.title, "Iqleb");
    assert_eq!(summary.body, "Converted 3 files, 2 with notes");
    assert!(summary.all_ok);
}

#[test]
fn summarize_partial_batch_counts_its_files_with_notes_in_the_title() {
    let outcomes = vec![
        noted("a.png", "a.jpg", &[FLATTENED], Vec::new()),
        err("b.png", "bad"),
        ok("c.png", "c.jpg"),
    ];
    let summary = summarize(&outcomes);
    assert_eq!(summary.title, "Iqleb — 2 of 3 converted, 1 with notes");
    assert_eq!(summary.body, "Failed: b.png");
    assert!(!summary.all_ok);
}

#[test]
fn console_report_lists_each_files_notes_and_warnings_under_it_like_the_cli() {
    let outcomes = vec![
        noted("C:\\in\\a.png", "C:\\in\\a.jpg", &[FLATTENED], Vec::new()),
        noted(
            "C:\\in\\b.pdf",
            "C:\\in\\b.txt",
            &[],
            vec![warning("image", Some(3), "Images are omitted.")],
        ),
    ];
    let (out, err) = reported(&outcomes);
    assert_eq!(
        out,
        "ok: C:\\in\\a.png -> C:\\in\\a.jpg\n\
         ok: C:\\in\\b.pdf -> C:\\in\\b.txt\n\
         Iqleb: Converted 2 files, 2 with notes\n"
    );
    assert_eq!(
        err,
        format!(
            "note: C:\\in\\a.png: {FLATTENED}\n\
             warning: C:\\in\\b.pdf: [fidelity-loss] image page 3: Images are omitted.\n"
        )
    );
}

#[test]
fn console_report_does_not_prefix_a_single_files_notes() {
    let outcomes = vec![noted("a.png", "a.jpg", &[FLATTENED], Vec::new())];
    let (_, err) = reported(&outcomes);
    assert_eq!(err, format!("note: {FLATTENED}\n"));
}

const CP1252_ERROR: &str = "'C:\\data\\sub\\cp1252.csv' isn't valid — expected UTF-8 text: the file is in an encoding other than UTF-8 (invalid byte 0xFC on line 2) — if its text is Western European, set the input encoding to windows-1252, if it is Central European, windows-1250, or if it is Turkish, windows-1254 (Text encoding in the desktop app, or --input-encoding on the command line); otherwise re-save the file as UTF-8 and try again
cp1252.csv was read with ';' as its delimiter, because ';' recurs in its first lines where ',', the default for its extension, does not.";

#[test]
fn summarize_single_failure_leads_with_the_cause_without_the_path_or_a_cli_flag() {
    let summary = summarize(&[err("C:\\data\\sub\\cp1252.csv", CP1252_ERROR)]);
    assert_eq!(
        summary.body,
        "cp1252.csv isn't valid — expected UTF-8 text: the file is in an encoding other than UTF-8 (invalid byte 0xFC on line 2)"
    );
}

#[test]
fn summarize_single_failure_caps_a_long_cause() {
    let summary = summarize(&[err(
        "a.csv",
        &format!("Failed while reading 'a.csv': {}", "x".repeat(400)),
    )]);
    assert_eq!(summary.body.chars().count(), MAX_TOAST_CAUSE_CHARS);
    assert!(summary.body.starts_with("Failed while reading a.csv: xxx"));
    assert!(summary.body.ends_with('…'));
}

const WRITE_DENIED: &str = "Could not reserve an output beside 'C:\\Users\\me\\Documents\\Projects\\Quarterly Reports\\2026\\Finance Department\\Budget Planning\\forecast.parquet': Zugriff verweigert (os error 5)";

const DEVICE_NAME: &str = "Failed while writing 'C:\\data\\con.parquet': Iqleb replaces only regular files, not symbolic links, devices, pipes or directories — choose a folder for converted files (--output-dir on the command line).";

const NAMES_EXHAUSTED: &str = "No free output name remains for 'C:\\data\\a.parquet' (tried the base name and suffixes 1 through 999).";

#[test]
fn summarize_single_failure_names_the_output_file_instead_of_its_path() {
    for (message, body) in [
        (
            WRITE_DENIED,
            "Could not reserve an output beside forecast.parquet: Zugriff verweigert (os error 5)",
        ),
        (
            DEVICE_NAME,
            "Failed while writing con.parquet: Iqleb replaces only regular files, not symbolic links, devices, pipes or directories",
        ),
        (
            NAMES_EXHAUSTED,
            "No free output name remains for a.parquet (tried the base name and suffixes 1 through 999).",
        ),
        (
            "Failed while writing 'C:\\data\\O'Brien.parquet': denied",
            "Failed while writing O'Brien.parquet: denied",
        ),
    ] {
        let summary = summarize(&[err("C:\\data\\forecast.csv", message)]);
        assert_eq!(summary.body, body);
    }
}

#[test]
fn name_quoted_paths_recognizes_windows_paths_on_any_host() {
    for (message, expected) in [
        (
            "Failed on 'C:/data/a.parquet': denied",
            "Failed on a.parquet: denied",
        ),
        (
            "Failed on 'c:\\data\\a.parquet': denied",
            "Failed on a.parquet: denied",
        ),
        (
            "Failed on '\\\\server\\share\\a.parquet': denied",
            "Failed on a.parquet: denied",
        ),
        (
            "Failed on '\\\\?\\C:\\data\\a.parquet': denied",
            "Failed on a.parquet: denied",
        ),
        (
            "Failed on '/data/a.parquet': denied",
            "Failed on a.parquet: denied",
        ),
        (
            "Failed on 'forecast.csv': denied",
            "Failed on 'forecast.csv': denied",
        ),
        ("it's don't", "it's don't"),
        (
            "Failed on 'C:x.parquet': denied",
            "Failed on 'C:x.parquet': denied",
        ),
    ] {
        assert_eq!(name_quoted_paths(message), expected, "{message}");
    }
}

#[test]
fn console_report_keeps_the_whole_failure_message() {
    for message in [CP1252_ERROR, DEVICE_NAME] {
        let (_, err) = reported(&[err("C:\\data\\input.csv", message)]);
        assert!(
            err.starts_with(&format!("failed: C:\\data\\input.csv: {message}\n")),
            "{err}"
        );
    }
}
