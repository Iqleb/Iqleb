use serde::Serialize;

use iqleb_core::{FanoutPart, SheetSelector};

use crate::batch::BatchJob;

mod folder;
mod judge;
mod render;
mod run;

pub(crate) use run::{combine_refusal, refuse_unsupported, run, run_combine, run_fanout};

const PLAN_VERSION: u8 = 1;
const BLANK_UNKNOWN: &str = "unknown until read";

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Verdict {
    WouldConvert,
    WouldSkip,
    Refused,
}

#[derive(Serialize)]
struct PlannedPart {
    unit: &'static str,
    part: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    blank: Option<&'static str>,
}

fn planned_part(job: &BatchJob) -> Option<PlannedPart> {
    let part = match job.options.sheet.as_ref().filter(|_| job.fanout)? {
        SheetSelector::Name(name) => name.clone(),
        SheetSelector::Index(index) => (index + 1).to_string(),
        _ => return None,
    };
    let (unit, blank) = match FanoutPart::for_format(job.format) {
        FanoutPart::Frame | FanoutPart::Page => ("frame", None),
        FanoutPart::Table => ("table", Some(BLANK_UNKNOWN)),
        FanoutPart::Slide => ("slide", None),
        FanoutPart::Message => ("message", None),
        FanoutPart::Member => ("member", None),
        FanoutPart::Sheet => ("sheet", Some(BLANK_UNKNOWN)),
    };
    Some(PlannedPart { unit, part, blank })
}

#[derive(Serialize)]
struct PlannedInput {
    input: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    inputs: Option<Vec<String>>,
    #[serde(flatten)]
    part: Option<PlannedPart>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    to: Option<&'static str>,
    status: Verdict,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    replaces: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    warnings: Vec<String>,
    #[serde(rename = "columnTypes", skip_serializing_if = "Option::is_none")]
    column_types: Option<iqleb_cli::column_types::RequestedColumnTypes>,
}

#[derive(Serialize)]
struct PlanDocument {
    plan: u8,
    total: usize,
    would_convert: usize,
    would_skip: usize,
    refused: usize,
    results: Vec<PlannedInput>,
}
