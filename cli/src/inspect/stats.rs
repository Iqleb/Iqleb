use super::*;

pub(super) fn sheet_word(format: InputFormat) -> &'static str {
    match format {
        InputFormat::Sqlite
        | InputFormat::Icalendar
        | InputFormat::Xpt
        | InputFormat::Xml
        | InputFormat::HtmlTables
        | InputFormat::Gpx
        | InputFormat::Geopackage => "tables",
        _ => "sheets",
    }
}

pub(super) fn stats_summary(scope: &StatsScope, format: InputFormat) -> String {
    let rows = pluralize(scope.rows, "row", "rows");
    match scope.source {
        StatsSource::Metadata => format!(
            "whole file, from Parquet metadata ({rows}){}",
            gaps_summary(scope.gaps.as_ref())
        ),
        StatsSource::Scan if scope.complete => format!("all {rows} scanned"),
        StatsSource::Scan if format.is_workbook() => {
            format!("first {rows} scanned (column types and the row count come from reading the whole sheet)")
        }
        StatsSource::Scan => {
            format!("first {rows} scanned (inspect reads only the start of a large file)")
        }
    }
}

fn gaps_summary(gaps: Option<&StatsGaps>) -> String {
    let Some(gaps) = gaps else {
        return String::new();
    };
    let names = |columns: Vec<String>| columns.join(", ");
    let mut text = String::new();
    if !gaps.scanned.is_empty() {
        text.push_str(&format!(
            "; minimum and maximum of {} read from the data",
            names(gaps.scanned.iter().map(|name| display_cell(name)).collect())
        ));
    }
    if !gaps.left_out.is_empty() {
        text.push_str(&format!(
            "; left out: {}",
            names(
                gaps.left_out
                    .iter()
                    .map(|left| format!(
                        "minimum and maximum of {} ({})",
                        display_cell(&left.column),
                        reason_text(left.reason)
                    ))
                    .collect()
            )
        ));
    }
    text
}

fn reason_text(reason: LeftOutReason) -> &'static str {
    match reason {
        LeftOutReason::ScanLimit => "too much data to scan within the limit",
        LeftOutReason::ScanFailed => "the data could not be scanned",
        LeftOutReason::FooterInexact => "the footer holds no exact value",
    }
}

pub(super) fn is_left_out(scope: &StatsScope, column: &str) -> bool {
    scope
        .gaps
        .as_ref()
        .is_some_and(|gaps| gaps.left_out.iter().any(|left| left.column == column))
}

pub(super) fn distinct_cell(stats: &ColumnStats) -> String {
    match stats.distinct {
        None => UNKNOWN_STAT.to_string(),
        Some(count) if stats.distinct_exact => group_digits(count),
        Some(count) => format!("≥{}", group_digits(count)),
    }
}

pub(super) fn display_value(text: &str) -> String {
    if text == NULL_CELL || text == UNKNOWN_STAT || text == LEFT_OUT_CELL {
        format!("\"{text}\"")
    } else {
        display_cell(text)
    }
}

pub(super) fn bound_cell(value: Option<&str>, left_out: bool) -> String {
    match value {
        None if left_out => LEFT_OUT_CELL.to_string(),
        value => stat_value(value),
    }
}

pub(super) fn stat_value(value: Option<&str>) -> String {
    const MAX: usize = 24;
    let Some(value) = value else {
        return UNKNOWN_STAT.to_string();
    };
    let value = display_value(value);
    if display_width(&value) <= MAX {
        return value;
    }
    format!("{}…", truncate_to_width(&value, MAX - 1))
}

pub(super) fn pad(value: &str, width: usize, right: bool) -> String {
    let fill = " ".repeat(width.saturating_sub(display_width(value)));
    if right {
        format!("{fill}{value}")
    } else {
        format!("{value}{fill}")
    }
}
