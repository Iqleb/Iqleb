use std::sync::Mutex;

use iqleb_core::{route_maturity, Family, InputFormat, Maturity, OutputFormat};

use crate::formats::format_name;
use crate::output::diagnostic;

pub(crate) const BETA_ROUTES_DOC: &str = "docs/reference/beta-routes.md";

static ANNOUNCED: Mutex<Vec<(InputFormat, OutputFormat)>> = Mutex::new(Vec::new());

pub(crate) fn maturity_of(input: InputFormat, output: OutputFormat) -> Maturity {
    match route_maturity(input, output) {
        Some(maturity) => maturity,
        None if input.family() == Family::Video && output.family() == Family::Video => {
            Maturity::Beta
        }
        None => Maturity::Stable,
    }
}

pub(crate) fn route_anchor(input: InputFormat, output: OutputFormat) -> String {
    let input = match input {
        InputFormat::ThreeGp => "3gp",
        InputFormat::ThreeG2 => "3g2",
        other => format_name(other),
    };
    format!("{input}-to-{}", output.token().replace('.', ""))
}

pub(crate) fn beta_notice(input: InputFormat, output: OutputFormat) -> String {
    if input.family() == Family::Video
        && output.family() == Family::Video
        && route_maturity(input, output).is_none()
    {
        return format!(
            "beta route: video remuxing to {} is still maturing. See {BETA_ROUTES_DOC} for its limits.",
            output.token()
        );
    }
    format!(
        "beta route: {} to {} runs normally but is still maturing; its limits are in {}#{}",
        format_name(input),
        output.token(),
        BETA_ROUTES_DOC,
        route_anchor(input, output)
    )
}

pub(crate) fn announce_beta(input: InputFormat, output: OutputFormat) {
    announce(input, output, maturity_of(input, output), |line| {
        diagnostic(format_args!("{line}"))
    });
}

fn announce(input: InputFormat, output: OutputFormat, maturity: Maturity, emit: impl FnOnce(&str)) {
    if !maturity.is_beta() {
        return;
    }
    let mut announced = ANNOUNCED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !announced.contains(&(input, output)) {
        announced.push((input, output));
        emit(&beta_notice(input, output));
    }
}

#[cfg(test)]
mod tests;
