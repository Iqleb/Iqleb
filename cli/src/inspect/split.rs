use iqleb_core::{plan_split, CsvOptions, SheetSelector, SplitPlan, TableSplit};
use std::path::Path;

use super::stats::pad;
use super::width::display_width;
use crate::output::{display_cell, group_digits, out, pluralize};

pub(super) fn split_plan(
    input: &Path,
    sheet: Option<&SheetSelector>,
    csv: &CsvOptions,
    split: &TableSplit,
    json: bool,
) -> Result<SplitPlan, String> {
    let bar = if json {
        indicatif::ProgressBar::hidden()
    } else {
        crate::single::spinner()
    };
    let cancellation = &crate::convert::CANCELLATION;
    let plan = plan_split(input, sheet, csv, split, cancellation, |progress| {
        bar.set_message(format!("{} rows counted", group_digits(progress.rows)));
    });
    bar.finish_and_clear();
    plan.map_err(|error| error.to_string())
}

pub(super) fn render_split(plan: &SplitPlan) {
    out(format_args!(""));
    if plan.too_many_sheets {
        out(format_args!(
            "split: more than {} sheets, the most one workbook can hold here; none are listed and a conversion would be refused",
            plan.sheet_limit
        ));
        return;
    }
    out(format_args!(
        "split ({}):",
        pluralize(plan.sheets.len() as u64, "sheet", "sheets")
    ));
    let names: Vec<String> = plan.sheets.iter().map(|s| display_cell(&s.name)).collect();
    let width = names.iter().map(|name| display_width(name)).max();
    for (sheet, name) in plan.sheets.iter().zip(&names) {
        out(format_args!(
            "  {}  {}{}",
            pad(name, width.unwrap_or(0), false),
            pluralize(sheet.rows, "row", "rows"),
            if sheet.follow_on {
                " (continues the sheet above)"
            } else {
                ""
            }
        ));
    }
}
