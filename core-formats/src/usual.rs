use crate::{routes, Family, InputFormat, Maturity, OutputFormat, Route};

pub fn usual_target(input: InputFormat) -> Option<Route> {
    let picked = match input {
        InputFormat::Srt => Some(OutputFormat::Vtt),
        InputFormat::Vtt => Some(OutputFormat::Srt),
        InputFormat::Mp4 | InputFormat::Mov => Some(OutputFormat::Mkv),
        _ => None,
    };
    let preferred_stable = match input.family() {
        Family::Tabular if input.is_workbook() => Some(OutputFormat::Csv),
        Family::Tabular => Some(OutputFormat::Xlsx),
        _ => None,
    };
    routes(input)
        .iter()
        .filter(|route| InputFormat::from_extension(route.output.extension()) != Some(input))
        .min_by_key(|route| match route.maturity {
            _ if Some(route.output) == picked => 0,
            Maturity::Stable if Some(route.output) == preferred_stable => 1,
            Maturity::Stable => 2,
            Maturity::Beta => 3,
        })
        .copied()
}
