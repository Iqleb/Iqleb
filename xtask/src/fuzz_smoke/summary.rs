use std::fmt::Write;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CrashClass {
    Panic,
    Oom,
    Timeout,
    StackOverflow,
    Crash,
}

impl CrashClass {
    pub(crate) fn name(self) -> &'static str {
        match self {
            CrashClass::Panic => "panic",
            CrashClass::Oom => "oom",
            CrashClass::Timeout => "timeout",
            CrashClass::StackOverflow => "stack-overflow",
            CrashClass::Crash => "crash",
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Stats {
    pub runs: Option<u64>,
    pub execs_per_sec: Option<u64>,
    pub new_units: Option<u64>,
    pub coverage: Option<u64>,
}

#[derive(Debug)]
pub(crate) struct TargetResult {
    pub target: String,
    pub seconds: u64,
    pub seeds: usize,
    pub stats: Stats,
    pub crashes: Vec<CrashClass>,
    pub unsaved: usize,
}

pub(crate) fn classify(output: &str) -> CrashClass {
    let has = |needle: &str| output.contains(needle);
    if has("out-of-memory") || has("allocation-size-too-big") {
        CrashClass::Oom
    } else if has("libFuzzer: timeout") {
        CrashClass::Timeout
    } else if has("stack-overflow") {
        CrashClass::StackOverflow
    } else if has("panicked at") {
        CrashClass::Panic
    } else {
        CrashClass::Crash
    }
}

pub(crate) fn parse_stats(output: &str) -> Stats {
    let stat = |key: &str| {
        output
            .lines()
            .find_map(|line| line.trim().strip_prefix(key)?.trim().parse().ok())
    };
    let coverage = output
        .lines()
        .filter(|line| line.starts_with('#'))
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            words.find(|word| *word == "cov:")?;
            words.next()?.parse().ok()
        })
        .next_back();
    Stats {
        runs: stat("stat::number_of_executed_units:"),
        execs_per_sec: stat("stat::average_exec_per_sec:"),
        new_units: stat("stat::new_units_added:"),
        coverage,
    }
}

fn cell(value: Option<u64>) -> String {
    value.map_or_else(|| "-".to_string(), |n| n.to_string())
}

fn crash_cell(crashes: &[CrashClass]) -> String {
    if crashes.is_empty() {
        return "0".to_string();
    }
    let classes: Vec<&str> = crashes.iter().map(|c| c.name()).collect();
    format!("{} ({})", crashes.len(), classes.join(", "))
}

pub(crate) fn line(result: &TargetResult) -> String {
    format!(
        "{}: {}s, {} seeds, runs {}, exec/s {}, new units {}, coverage {}, crashes {}",
        result.target,
        result.seconds,
        result.seeds,
        cell(result.stats.runs),
        cell(result.stats.execs_per_sec),
        cell(result.stats.new_units),
        cell(result.stats.coverage),
        crash_cell(&result.crashes),
    )
}

pub(crate) fn total_crashes(results: &[TargetResult]) -> usize {
    results.iter().map(|r| r.crashes.len()).sum()
}

pub(crate) fn crash_report(results: &[TargetResult], artifacts: &str) -> String {
    let mut report = format!(
        "{} crash(es) found; minimised inputs are kept outside the repository in {artifacts}. \
         They may be memory-class findings: report them privately per SECURITY.md and never \
         commit or paste them",
        total_crashes(results)
    );
    let unsaved: usize = results.iter().map(|r| r.unsaved).sum();
    if unsaved > 0 {
        write!(
            report,
            ". {unsaved} of them left no input file: the target ended before libFuzzer could \
             save it, as a Rust panic does on Windows; reproduce it on Linux to get the input"
        )
        .expect("write to string");
    }
    report
}

pub(crate) fn markdown(results: &[TargetResult], date: &str) -> String {
    let mut out = format!(
        "# Fuzz smoke {date}\n\n| target | seconds | seeds | runs | exec/s | new units | coverage | crashes |\n| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |\n"
    );
    for r in results {
        writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} | {} |",
            r.target,
            r.seconds,
            r.seeds,
            cell(r.stats.runs),
            cell(r.stats.execs_per_sec),
            cell(r.stats.new_units),
            cell(r.stats.coverage),
            crash_cell(&r.crashes),
        )
        .expect("write to string");
    }
    writeln!(out, "\nTotal crashes: {}", total_crashes(results)).expect("write to string");
    out
}

pub(crate) fn civil_date(unix_seconds: u64) -> String {
    let days = (unix_seconds / 86_400) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}
