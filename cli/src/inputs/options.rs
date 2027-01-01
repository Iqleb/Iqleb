use std::path::{Path, PathBuf};

use iqleb_core::{Family, InputFormat, OutputFormat, SheetSelector};

use super::expand::expand_inputs;
use crate::batch::PlanError;
use crate::output::print_batch_json;

pub(crate) fn reject_max_size_off_jpeg_image(
    format: InputFormat,
    to: OutputFormat,
    has_max_size: bool,
) -> Result<(), String> {
    if !has_max_size || to == OutputFormat::Jpeg {
        return Ok(());
    }
    let cause = if format.family() == Family::Image {
        to.to_string()
    } else {
        format!("from {format} input")
    };
    Err(format!(
        "--max-size only applies to JPEG output from an image, not {cause}."
    ))
}

pub(crate) fn reject_svg_size_off_svg(
    format: InputFormat,
    has_svg_size: bool,
) -> Result<(), String> {
    if !has_svg_size || format == InputFormat::Svg {
        return Ok(());
    }
    Err(format!(
        "--svg-size only applies to SVG input, not {format} input."
    ))
}

pub(crate) fn reject_stream_selection_off_video(format: InputFormat) -> Result<(), String> {
    let selection = crate::convert::video_selection();
    if !selection.is_explicit() || format.family() == Family::Video {
        return Ok(());
    }
    let flag = if selection.video_stream.is_some() {
        "--video-stream"
    } else {
        "--audio-stream"
    };
    Err(format!(
        "{flag} only applies to video input, not {format} input."
    ))
}

pub(crate) fn reject_fail_on_loss_document(
    input: &str,
    format: InputFormat,
    to: OutputFormat,
) -> Result<(), String> {
    if !crate::convert::fail_on_loss()
        || format.family() != Family::Document
        || matches!(
            to,
            OutputFormat::Markdown | OutputFormat::Docx | OutputFormat::Pptx
        )
    {
        return Ok(());
    }
    Err(format!(
        "--fail-on-loss doesn't apply to document conversions to {to} yet: '{input}' is a {format}."
    ))
}

pub(crate) fn parse_selector(raw: &str, inputs: &[PathBuf]) -> SheetSelector {
    let selector = raw.parse::<SheetSelector>().expect("infallible");
    let names_a_sheet = raw != "all"
        && matches!(selector, SheetSelector::All)
        && inputs.iter().any(|input| {
            InputFormat::from_path(input).is_ok_and(InputFormat::has_sheets)
                && iqleb_core::sheets(input)
                    .is_ok_and(|sheets| sheets.iter().any(|sheet| sheet.name == raw))
        });
    if names_a_sheet {
        SheetSelector::Name(raw.to_string())
    } else {
        selector
    }
}

pub(crate) fn typed_selector_flag() -> &'static str {
    std::env::args()
        .find_map(|arg| {
            let name = arg.split('=').next()?.to_string();
            ["--table", "--record", "--message", "--sheet"]
                .into_iter()
                .find(|flag| *flag == name)
        })
        .unwrap_or("--sheet")
}

pub(crate) fn reject_inapplicable_output_flags(
    to: Option<OutputFormat>,
    output: Option<&Path>,
    codec: bool,
    row_group_size: bool,
    output_no_header: bool,
    line_ending: bool,
    output_delimiter: bool,
) -> Result<(), PlanError> {
    let Some(to) = to.or_else(|| crate::single::explicit_target(None, output)) else {
        return Ok(());
    };
    if output_delimiter && to != OutputFormat::DelimitedText {
        return Err(PlanError::Core(
            iqleb_core::IqlebError::UnsupportedOutputDelimiter { to },
        ));
    }
    if to != OutputFormat::Parquet {
        for (flag, used) in [("--codec", codec), ("--row-group-size", row_group_size)] {
            if used {
                return Err(format!("{flag} only applies to Parquet output, not {to}.").into());
            }
        }
    }
    if !matches!(
        to,
        OutputFormat::Csv | OutputFormat::Tsv | OutputFormat::Psv | OutputFormat::DelimitedText
    ) {
        for (flag, used) in [
            ("--output-no-header", output_no_header),
            ("--line-ending", line_ending),
        ] {
            if used {
                return Err(format!(
                    "{flag} only applies to CSV, TSV, PSV and delimited text output, not {to}."
                )
                .into());
            }
        }
    }
    Ok(())
}

pub(crate) fn refuse_options(
    error: impl Into<PlanError>,
    inputs: &[PathBuf],
    output: Option<&Path>,
    json: bool,
) -> String {
    let error = error.into();
    let message = error.to_string();
    let piped = output.is_some_and(|path| path.as_os_str() == "-")
        || inputs.iter().any(|path| path.as_os_str() == "-");
    let files = (json && !piped)
        .then(|| expand_inputs(inputs.to_vec()).ok())
        .flatten();
    let Some(files) = files else {
        return message;
    };
    let results = files
        .iter()
        .map(|input| error.failed(input, None))
        .collect();
    print_batch_json(results, files.len());
    format!("{0} of {0} conversions failed.", files.len())
}
