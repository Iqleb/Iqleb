use super::*;
use iqleb_core::rich_content::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticSeverity,
    FidelityImpact,
};
use iqleb_core::{ColumnStats, LeftOut, LeftOutReason, StatsGaps, StatsScope, StatsSource};

#[test]
fn compact_preview_handles_empty_whitespace_and_boundaries() {
    let exactly_240 = "x".repeat(240);
    let expected_at_boundary = format!("{}…", "x".repeat(240));
    let cases: Vec<(String, bool, String)> = vec![
        ("".to_string(), false, UNKNOWN_STAT.to_string()),
        ("   \n\t".to_string(), false, UNKNOWN_STAT.to_string()),
        ("hello".to_string(), false, "hello".to_string()),
        ("hello".to_string(), true, "hello…".to_string()),
        ("a  b".to_string(), false, "a b…".to_string()),
        (exactly_240.clone(), false, exactly_240),
        ("x".repeat(241), false, expected_at_boundary),
    ];
    for (input, known_truncated, expected) in cases {
        assert_eq!(
            compact_preview(&input, known_truncated),
            expected,
            "input={input:?} known_truncated={known_truncated}"
        );
    }
}

fn stats_scope(source: StatsSource, rows: u64, complete: bool) -> StatsScope {
    StatsScope {
        source,
        rows,
        complete,
        gaps: None,
    }
}

#[test]
fn stats_summary_covers_metadata_scan_partial_and_complete() {
    let metadata = stats_scope(StatsSource::Metadata, 100, true);
    assert_eq!(
        stats_summary(&metadata, InputFormat::Parquet),
        "whole file, from Parquet metadata (100 rows)"
    );

    let scan_complete = stats_scope(StatsSource::Scan, 50, true);
    assert_eq!(
        stats_summary(&scan_complete, InputFormat::Csv),
        "all 50 rows scanned"
    );

    let scan_partial = stats_scope(StatsSource::Scan, 1000, false);
    assert_eq!(
        stats_summary(&scan_partial, InputFormat::Csv),
        "first 1,000 rows scanned (inspect reads only the start of a large file)"
    );
}

#[test]
fn stats_summary_says_the_whole_sheet_was_read_for_every_workbook_format() {
    let scope = stats_scope(StatsSource::Scan, 8192, false);
    let whole = "first 8,192 rows scanned (column types and the row count come from reading the whole sheet)";
    for format in [
        InputFormat::Xlsx,
        InputFormat::Xls,
        InputFormat::Xlsb,
        InputFormat::Ods,
    ] {
        assert_eq!(stats_summary(&scope, format), whole, "{format:?}");
    }
    let complete = stats_scope(StatsSource::Scan, 50, true);
    for format in [InputFormat::Xls, InputFormat::Xlsb, InputFormat::Ods] {
        assert_eq!(
            stats_summary(&complete, format),
            "all 50 rows scanned",
            "{format:?}"
        );
    }
    for format in [
        InputFormat::Csv,
        InputFormat::Json,
        InputFormat::Sqlite,
        InputFormat::Avro,
    ] {
        assert_eq!(
            stats_summary(&scope, format),
            "first 8,192 rows scanned (inspect reads only the start of a large file)",
            "{format:?}"
        );
    }
}

fn stats(distinct: Option<u64>, distinct_exact: bool) -> ColumnStats {
    ColumnStats {
        null_count: None,
        min: None,
        max: None,
        distinct,
        distinct_exact,
    }
}

#[test]
fn distinct_cell_reports_unknown_exact_and_estimated() {
    assert_eq!(distinct_cell(&stats(None, false)), UNKNOWN_STAT);
    assert_eq!(distinct_cell(&stats(Some(1234), true)), "1,234");
    assert_eq!(distinct_cell(&stats(Some(500), false)), "≥500");
}

#[test]
fn stat_value_truncates_only_past_24_chars() {
    assert_eq!(stat_value(None), UNKNOWN_STAT);
    let exactly_24 = "a".repeat(24);
    assert_eq!(stat_value(Some(&exactly_24)), exactly_24);
    let over_24 = "a".repeat(25);
    let expected = format!("{}…", "a".repeat(23));
    assert_eq!(stat_value(Some(&over_24)), expected);
}

#[test]
fn pad_aligns_by_unicode_char_count_not_bytes() {
    assert_eq!(pad("ab", 5, false), "ab   ");
    assert_eq!(pad("ab", 5, true), "   ab");
    assert_eq!(pad("é", 3, false), "é  ");
}

#[test]
fn severity_label_maps_both_variants() {
    assert_eq!(severity_label(DiagnosticSeverity::Warning), "warning");
    assert_eq!(severity_label(DiagnosticSeverity::Error), "error");
}

#[test]
fn sheet_word_calls_sqlite_tables_everything_else_sheets() {
    assert_eq!(sheet_word(InputFormat::Sqlite), "tables");
    assert_eq!(sheet_word(InputFormat::Xlsx), "sheets");
    assert_eq!(sheet_word(InputFormat::Csv), "sheets");
}

fn diag(object: Option<&str>, code: DiagnosticCode, construct: &str, message: &str) -> Diagnostic {
    Diagnostic {
        code,
        severity: DiagnosticSeverity::Warning,
        location: DiagnosticLocation {
            package_part: None,
            page: None,
            slide: None,
            object: object.map(String::from),
        },
        construct: construct.to_string(),
        action: DiagnosticAction::Omitted,
        fidelity_impact: FidelityImpact::Minor,
        message: message.to_string(),
        reason: None,
    }
}

fn sorted_order(mut diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diagnostics.sort_by(|left, right| diagnostic_key(left).cmp(&diagnostic_key(right)));
    diagnostics
}

#[test]
fn diagnostic_key_sorts_by_location_then_code_then_construct_then_message() {
    let by_message_first = diag(None, DiagnosticCode::ExternalResource, "x", "a");
    let by_message_second = diag(None, DiagnosticCode::ExternalResource, "x", "b");
    assert_eq!(
        sorted_order(vec![by_message_second.clone(), by_message_first.clone()]),
        vec![by_message_first, by_message_second]
    );

    let by_construct_first = diag(None, DiagnosticCode::ExternalResource, "a", "z");
    let by_construct_second = diag(None, DiagnosticCode::ExternalResource, "b", "a");
    assert_eq!(
        sorted_order(vec![
            by_construct_second.clone(),
            by_construct_first.clone()
        ]),
        vec![by_construct_first, by_construct_second]
    );

    let by_code_first = diag(None, DiagnosticCode::ExternalResource, "z", "a");
    let by_code_second = diag(None, DiagnosticCode::MissingBackend, "a", "a");
    assert_eq!(
        sorted_order(vec![by_code_second.clone(), by_code_first.clone()]),
        vec![by_code_first, by_code_second]
    );

    let by_location_first = diag(None, DiagnosticCode::MissingBackend, "a", "a");
    let by_location_second = diag(Some("x"), DiagnosticCode::ExternalResource, "a", "a");
    assert_eq!(
        sorted_order(vec![by_location_second.clone(), by_location_first.clone()]),
        vec![by_location_first, by_location_second]
    );
}

#[test]
fn display_text_escapes_controls_and_keeps_everything_else() {
    assert_eq!(display_text("a\tb"), "a\\tb");
    assert_eq!(display_text("a\nb"), "a\\nb");
    assert_eq!(display_text("a\rb"), "a\\rb");
    assert_eq!(display_text("a\u{1b}[8mb"), "a\\u{1B}[8mb");
    assert_eq!(display_text("a\u{7}b"), "a\\u{7}b");
    assert_eq!(display_text("a\u{85}b"), "a\\u{85}b");
    assert_eq!(display_text("a\u{202E}b"), "a\\u{202E}b");
    assert_eq!(display_text("a\u{61C}b"), "a\\u{61C}b");
    let untouched = "say \"hi\" \\ café 日本 ∅";
    assert_eq!(display_text(untouched), untouched);
}

#[test]
fn display_cell_quotes_only_values_with_edge_whitespace() {
    assert_eq!(display_cell(""), "");
    assert_eq!(display_cell(" "), "\" \"");
    assert_eq!(display_cell("  x"), "\"  x\"");
    assert_eq!(display_cell("x "), "\"x \"");
    assert_eq!(display_cell("\t"), "\"\\t\"");
    assert_eq!(display_cell("a b"), "a b");
    assert_eq!(display_cell("a\tb"), "a\\tb");
    assert_eq!(display_cell("\"q\""), "\"q\"");
}

#[test]
fn display_value_quotes_the_placeholders_and_nothing_else() {
    assert_eq!(display_value("∅"), "\"∅\"");
    assert_eq!(display_value("—"), "\"—\"");
    assert_eq!(display_value("∅∅"), "∅∅");
    assert_eq!(display_value("—x"), "—x");
    assert_eq!(display_value(" x"), "\" x\"");
    assert_eq!(display_value(""), "");
    assert_eq!(stat_value(Some("—")), "\"—\"");
    assert_eq!(stat_value(None), UNKNOWN_STAT);
}

#[test]
fn stat_value_escapes_before_measuring_the_24_char_limit() {
    assert_eq!(stat_value(Some("a\tb")), "a\\tb");
    assert_eq!(stat_value(Some(" ")), "\" \"");
    let tabs = "\t".repeat(13);
    let expected = format!("\"{}…", "\\t".repeat(11));
    assert_eq!(stat_value(Some(&tabs)), expected);
}

#[test]
fn pad_measures_the_escaped_cell() {
    let cell = stat_value(Some("a\tb"));
    assert_eq!(pad(&cell, 6, false), "a\\tb  ");
}

#[test]
fn display_width_counts_terminal_columns() {
    let cases = [
        ("abc", 3),
        ("日本語", 6),
        ("ＡＢ", 4),
        ("e\u{301}e\u{301}e\u{301}", 3),
        ("👨\u{200D}👩\u{200D}👧", 2),
        ("🇯🇵", 2),
        ("a\u{200B}b", 2),
        ("שלום", 4),
    ];
    for (value, expected) in cases {
        assert_eq!(display_width(value), expected, "value={value:?}");
    }
}

#[test]
fn truncate_to_width_never_splits_a_cluster() {
    assert_eq!(truncate_to_width("日本語", 5), "日本");
    assert_eq!(truncate_to_width("e\u{301}e\u{301}", 1), "e\u{301}");
    assert_eq!(truncate_to_width("👨\u{200D}👩x", 1), "");
    assert_eq!(truncate_to_width("abc", 2), "ab");
}

fn gapped(scanned: &[&str], left_out: &[(&str, LeftOutReason)]) -> StatsScope {
    StatsScope {
        source: StatsSource::Metadata,
        rows: 20_000,
        complete: true,
        gaps: Some(StatsGaps {
            scanned: scanned.iter().map(|name| (*name).to_owned()).collect(),
            left_out: left_out
                .iter()
                .map(|(column, reason)| LeftOut {
                    column: (*column).to_owned(),
                    reason: *reason,
                })
                .collect(),
        }),
    }
}

#[test]
fn stats_summary_names_the_columns_read_from_the_data_and_the_ones_left_out() {
    assert_eq!(
        stats_summary(&gapped(&["s"], &[]), InputFormat::Parquet),
        "whole file, from Parquet metadata (20,000 rows); minimum and maximum of s read from the data"
    );
    assert_eq!(
        stats_summary(
            &gapped(
                &["s", "t"],
                &[
                    ("u", LeftOutReason::ScanLimit),
                    ("f", LeftOutReason::FooterInexact),
                    ("w", LeftOutReason::ScanFailed),
                ]
            ),
            InputFormat::Parquet
        ),
        "whole file, from Parquet metadata (20,000 rows); minimum and maximum of s, t read from the data; left out: minimum and maximum of u (too much data to scan within the limit), minimum and maximum of f (the footer holds no exact value), minimum and maximum of w (the data could not be scanned)"
    );
}

#[test]
fn a_left_out_column_shows_the_marker_only_where_a_bound_is_missing() {
    let scope = gapped(&["s"], &[("u", LeftOutReason::ScanLimit)]);
    assert!(is_left_out(&scope, "u"));
    assert!(!is_left_out(&scope, "s"));
    assert!(!is_left_out(&scope, "U"));
    let plain = stats_scope(StatsSource::Metadata, 1, true);
    assert!(!is_left_out(&plain, "u"));
    assert_eq!(bound_cell(None, true), LEFT_OUT_CELL);
    assert_eq!(bound_cell(None, false), UNKNOWN_STAT);
    assert_eq!(bound_cell(Some("a"), true), "a");
    assert_eq!(bound_cell(Some("a"), false), "a");
    assert_eq!(bound_cell(Some(LEFT_OUT_CELL), false), "\"(left out)\"");
}
