use crate::fuzz_smoke::summary::{
    civil_date, classify, line, markdown, parse_stats, total_crashes, CrashClass, Stats,
    TargetResult,
};

const OUTPUT: &str = "INFO: Seed: 1\n#2\tINITED cov: 10 ft: 11 corp: 2/9b exec/s: 0 rss: 40Mb\n\
#500\tNEW    cov: 25 ft: 30 corp: 4/20b lim: 4 exec/s: 99 rss: 41Mb\n\
#900\tDONE   cov: 25 ft: 30 corp: 4/20b lim: 4 exec/s: 99 rss: 41Mb\n\
stat::number_of_executed_units: 900\nstat::average_exec_per_sec:     180\n\
stat::new_units_added:         3\nstat::slowest_unit_time_sec:    0\n";

fn result(crashes: Vec<CrashClass>) -> TargetResult {
    TargetResult {
        target: "avro_read".into(),
        seconds: 30,
        seeds: 12,
        stats: parse_stats(OUTPUT),
        crashes,
        unsaved: 0,
    }
}

#[test]
fn final_stats_and_the_last_coverage_figure_are_read() {
    assert_eq!(
        parse_stats(OUTPUT),
        Stats {
            runs: Some(900),
            execs_per_sec: Some(180),
            new_units: Some(3),
            coverage: Some(25)
        }
    );
    assert_eq!(parse_stats("nothing"), Stats::default());
}

#[test]
fn crash_classes_come_from_the_fuzzer_message() {
    let cases = [
        (
            "ERROR: libFuzzer: out-of-memory (used: 3000Mb)",
            CrashClass::Oom,
        ),
        (
            "ERROR: AddressSanitizer: allocation-size-too-big",
            CrashClass::Oom,
        ),
        (
            "ERROR: libFuzzer: timeout after 20 seconds",
            CrashClass::Timeout,
        ),
        (
            "ERROR: AddressSanitizer: stack-overflow on address",
            CrashClass::StackOverflow,
        ),
        ("thread panicked at core/src/x.rs:1:1", CrashClass::Panic),
        (
            "ERROR: AddressSanitizer: heap-use-after-free",
            CrashClass::Crash,
        ),
    ];
    for (text, class) in cases {
        assert_eq!(classify(text), class, "{text}");
    }
}

#[test]
fn class_names_are_generic() {
    let names: Vec<_> = [
        CrashClass::Panic,
        CrashClass::Oom,
        CrashClass::Timeout,
        CrashClass::StackOverflow,
        CrashClass::Crash,
    ]
    .map(|c| c.name())
    .into();
    assert_eq!(
        names,
        ["panic", "oom", "timeout", "stack-overflow", "crash"]
    );
}

#[test]
fn the_line_and_table_carry_counts_and_classes_only() {
    let clean = result(vec![]);
    assert_eq!(
        line(&clean),
        "avro_read: 30s, 12 seeds, runs 900, exec/s 180, new units 3, coverage 25, crashes 0"
    );
    let crashed = result(vec![CrashClass::Oom, CrashClass::Panic]);
    assert!(line(&crashed).ends_with("crashes 2 (oom, panic)"));
    let table = markdown(&[clean, crashed], "2026-10-19");
    assert!(table.starts_with("# Fuzz smoke 2026-10-19\n"));
    assert!(table.contains("| avro_read | 30 | 12 | 900 | 180 | 3 | 25 | 2 (oom, panic) |"));
    assert!(table.ends_with("Total crashes: 2\n"));
}

#[test]
fn missing_figures_print_a_dash() {
    let mut r = result(vec![]);
    r.stats = Stats::default();
    assert!(line(&r).contains("runs -, exec/s -, new units -, coverage -"));
}

#[test]
fn crashes_are_totalled_across_targets() {
    let all = [
        result(vec![CrashClass::Crash]),
        result(vec![]),
        result(vec![CrashClass::Oom; 2]),
    ];
    assert_eq!(total_crashes(&all), 3);
}

#[test]
fn dates_are_civil_utc() {
    assert_eq!(civil_date(0), "1970-01-01");
    assert_eq!(civil_date(951_782_400), "2000-02-29");
    assert_eq!(civil_date(1_760_832_000), "2025-10-19");
    assert_eq!(civil_date(1_791_936_000), "2026-10-14");
    for (seconds, date) in [
        (5_443_200, "1970-03-05"),
        (946_598_400, "1999-12-31"),
        (1_709_164_800, "2024-02-29"),
        (1_792_368_000, "2026-10-19"),
        (2_147_472_000, "2038-01-19"),
        (4_107_542_400, "2100-03-01"),
    ] {
        assert_eq!(civil_date(seconds), date, "{seconds}");
    }
    assert_eq!(civil_date(86_399), "1970-01-01");
    assert_eq!(civil_date(86_400), "1970-01-02");
}
