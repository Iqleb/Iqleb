use std::path::{Path, PathBuf};

use iqleb_cli::{OutputCompression, TargetFormat};
use iqleb_core::{
    sheet_output_path, Codec, ConvertOptions, CsvOptions, DelimitedOutputOptions, Family,
    FanoutPart, ImageOptions, InputFormat, OutputFormat, SheetSelector,
};

use crate::batch::{execute_batch, BatchJob, PlanError};
use crate::existing::IfExists;
use crate::output::{group_digits, pluralize};
use crate::single::planned_target;

fn numbered_parts(count: usize) -> Vec<(SheetSelector, String)> {
    let width = count.to_string().len().max(3);
    (0..count)
        .map(|index| {
            (
                SheetSelector::Index(index),
                format!("{:0width$}", index + 1),
            )
        })
        .collect()
}

fn check_fanout_size(input: &Path, count: usize, format: InputFormat) -> Result<(), String> {
    let part = FanoutPart::for_format(format);
    iqleb_core::check_fanout_size(count, part).map_err(|refusal| {
        let flag = part.flag();
        format!(
            "'{}' has {} — more than the {} outputs one '{flag} all' run writes. Convert one with '{flag} N'.",
            input.display(),
            pluralize(count as u64, part.tag(), part.plural()),
            group_digits(refusal.ceiling as u64)
        )
    })
}

fn check_fanout_bytes(
    input: &Path,
    count: usize,
    format: InputFormat,
    to: OutputFormat,
) -> Result<(), PlanError> {
    let part = FanoutPart::for_format(format);
    let checked = iqleb_core::check_fanout_bytes(input, to).map_err(PlanError::Core)?;
    checked.map_err(|refusal| iqleb_core::fanout_bytes_message(input, count, part, &refusal).into())
}

pub(crate) const SELECTOR_FLAGS: &str = "a --sheet, --table or --page selector";

pub(crate) fn is_collection(format: InputFormat) -> bool {
    matches!(format, InputFormat::Ttc | InputFormat::Otc)
}

fn takes_selector(format: InputFormat, to: Option<OutputFormat>) -> bool {
    format.has_sheets()
        || is_collection(format)
        || format.family() == Family::Image
        || (format.family() == Family::Presentation
            && !matches!(to, Some(OutputFormat::Pdf | OutputFormat::Pptx)))
        || (format == InputFormat::Pdf && to.is_some_and(iqleb_core::pdf_selects_tables))
}

pub(crate) fn selector_extensions(keep: impl Fn(InputFormat) -> bool) -> String {
    iqleb_core::INPUT_EXTENSIONS
        .iter()
        .filter(|extension| InputFormat::from_extension(extension).is_some_and(&keep))
        .map(|extension| format!(".{extension}"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn selector_refusal(
    input: &Path,
    format: InputFormat,
    flag: &str,
    all_hints: bool,
) -> String {
    let (table_all, page_all, message_all) = if all_hints {
        (
            ", as '--table all'",
            ", as '--page all'",
            ", as '--message all'",
        )
    } else {
        ("", "", "")
    };
    let decks = if all_hints {
        format!(
            " and presentation files ({}, as '--page all', converted to PNG or JPG) and font collections ({}, as '--page all')",
            selector_extensions(|format| format.family() == Family::Presentation),
            selector_extensions(is_collection)
        )
    } else {
        String::new()
    };
    format!(
        "'{}' is {} — {flag} only applies to spreadsheet workbooks ({}), SQLite databases ({}{table_all}), iCalendar files ({}{table_all}), SAS transport files ({}{table_all}), XML files ({}{table_all}), GPX and GeoPackage files ({}{table_all}), mailboxes ({}{message_all}), PDF tables ({}{table_all}, written to CSV, TSV, PSV, JSON, JSONL, Parquet, Arrow or ODS), image files ({}{page_all}){decks}.",
        input.display(),
        format,
        selector_extensions(InputFormat::is_workbook),
        selector_extensions(|format| format == InputFormat::Sqlite),
        selector_extensions(|format| format == InputFormat::Icalendar),
        selector_extensions(|format| format == InputFormat::Xpt),
        selector_extensions(|format| format == InputFormat::Xml),
        selector_extensions(|format| matches!(format, InputFormat::Gpx | InputFormat::Geopackage)),
        selector_extensions(|format| format == InputFormat::Mbox),
        selector_extensions(|format| format == InputFormat::Pdf),
        selector_extensions(|format| format.family() == Family::Image),
    )
}

pub(crate) fn check_selector(
    input: &Path,
    (format, to): (InputFormat, Option<OutputFormat>),
    flag: &str,
) -> Result<(), String> {
    if takes_selector(format, to) {
        return Ok(());
    }
    if format == InputFormat::Pdf && to == Some(OutputFormat::Xlsx) {
        return Err(format!(
            "'{}' is {} — {flag} does not apply to XLSX output, which holds every detected table as a sheet of its own. To write one table, use --to csv, tsv, psv, json, jsonl, parquet, arrow or ods.",
            input.display(),
            format
        ));
    }
    if format == InputFormat::Pdf {
        return Err(format!(
            "'{}' is {} — {flag} has nothing to select: PDF conversion always converts every page and has no page-selection feature.",
            input.display(),
            format
        ));
    }
    Err(selector_refusal(input, format, flag, true))
}

pub(crate) type PlannedJobs = Vec<(PathBuf, Result<BatchJob, PlanError>)>;

#[allow(clippy::too_many_arguments)]
pub(crate) fn plan_fanout(
    inputs: &[PathBuf],
    to: Option<TargetFormat>,
    output_compression: Option<OutputCompression>,
    codec: Codec,
    row_group_size: usize,
    jobs: Option<usize>,
    verify: bool,
    csv: CsvOptions,
    delimited: DelimitedOutputOptions,
    image: ImageOptions,
    pdf: iqleb_core::PdfPageOptions,
    output_dir: Option<&Path>,
    source_root: Option<&Path>,
    keep_refusals: bool,
) -> Result<PlannedJobs, String> {
    let mut planned: Vec<(PathBuf, Result<BatchJob, PlanError>)> = Vec::new();
    for input in inputs {
        let format = match crate::inputs::input_format(input) {
            Ok(format) => format,
            Err(error) => {
                planned.push((input.clone(), Err(error)));
                continue;
            }
        };
        let is_image = format.family() == Family::Image;
        let is_deck = format.family() == Family::Presentation;
        let is_fonts = is_collection(format);
        if let Err(message) = check_selector(
            input,
            (format, crate::single::explicit_target(to, None)),
            SELECTOR_FLAGS,
        ) {
            if inputs.len() == 1 && !keep_refusals {
                return Err(message);
            }
            planned.push((input.clone(), Err(message.into())));
            continue;
        }
        if let Err(message) = iqleb_cli::column_types::refuse_unless_delimited(input, format, &csv)
        {
            planned.push((input.clone(), Err(message.into())));
            continue;
        }
        let to = match planned_target(format, to, None) {
            Ok(target) => target,
            Err(error) => {
                planned.push((input.clone(), Err(error)));
                continue;
            }
        };
        if let Err(message) =
            crate::inputs::reject_max_size_off_jpeg_image(format, to, image.max_bytes().is_some())
                .and_then(|()| {
                    crate::inputs::reject_svg_size_off_svg(format, image.svg_size().is_some())
                })
                .and_then(|()| crate::inputs::reject_stream_selection_off_video(format))
        {
            planned.push((
                input.clone(),
                Err(format!("{}: {message}", input.display()).into()),
            ));
            continue;
        }
        if let Err(message) =
            crate::inputs::reject_fail_on_loss_document(&input.display().to_string(), format, to)
        {
            planned.push((input.clone(), Err(message.into())));
            continue;
        }
        let parts: Vec<(SheetSelector, String)> = if is_deck {
            match iqleb_core::plan_deck_images(
                input,
                crate::convert::slide_dpi(),
                &crate::convert::CANCELLATION,
            ) {
                Ok(plan) => {
                    if let Err(message) = check_fanout_size(input, plan.slides, format) {
                        planned.push((input.clone(), Err(message.into())));
                        continue;
                    }
                    if let Err(refusal) = iqleb_core::check_deck_fanout_bytes(&plan, to) {
                        let message = iqleb_core::fanout_bytes_message(
                            input,
                            plan.slides,
                            FanoutPart::Slide,
                            &refusal,
                        );
                        planned.push((input.clone(), Err(message.into())));
                        continue;
                    }
                    numbered_parts(plan.slides)
                }
                Err(error) => {
                    planned.push((input.clone(), Err(PlanError::Core(error))));
                    continue;
                }
            }
        } else if is_fonts {
            match iqleb_core::font::member_count(input) {
                Ok(count) => {
                    if let Err(message) = check_fanout_size(input, count, format) {
                        planned.push((input.clone(), Err(message.into())));
                        continue;
                    }
                    numbered_parts(count)
                }
                Err(error) => {
                    planned.push((input.clone(), Err(PlanError::Core(error))));
                    continue;
                }
            }
        } else if is_image {
            match iqleb_core::frame_count(input) {
                Ok(count) => {
                    if let Err(message) = check_fanout_size(input, count, format) {
                        planned.push((input.clone(), Err(message.into())));
                        continue;
                    }
                    if let Err(error) = check_fanout_bytes(input, count, format, to) {
                        planned.push((input.clone(), Err(error)));
                        continue;
                    }
                    (0..count)
                        .map(|index| (SheetSelector::Index(index), (index + 1).to_string()))
                        .collect()
                }
                Err(error) => {
                    planned.push((input.clone(), Err(PlanError::Core(error))));
                    continue;
                }
            }
        } else {
            match iqleb_core::sheets(input) {
                Ok(sheets) => {
                    if let Some(error) = iqleb_core::no_cell_sheets_error(input, &sheets) {
                        planned.push((input.clone(), Err(PlanError::Core(error))));
                        continue;
                    }
                    let names: Vec<String> = sheets
                        .into_iter()
                        .filter(|sheet| sheet.kind.holds_cells())
                        .map(|sheet| sheet.name)
                        .collect();
                    if names.is_empty() {
                        let error = if format == InputFormat::Sqlite {
                            PlanError::Core(iqleb_core::no_tables_error(input))
                        } else {
                            format!("'{}' has no sheets.", input.display()).into()
                        };
                        planned.push((input.clone(), Err(error)));
                        continue;
                    }
                    if let Err(message) = check_fanout_size(input, names.len(), format) {
                        planned.push((input.clone(), Err(message.into())));
                        continue;
                    }
                    names
                        .into_iter()
                        .map(|name| (SheetSelector::Name(name.clone()), name))
                        .collect()
                }
                Err(error) => {
                    planned.push((input.clone(), Err(PlanError::Core(error))));
                    continue;
                }
            }
        };

        let pnm_extension = pnm_names::shared_pnm_extension(input, format, to, parts.len());
        for (selector, name) in parts {
            let mut output = sheet_output_path(&crate::inputs::source_of(input), &name, to);
            if let Some(extension) = &pnm_extension {
                output.set_extension(extension);
            }
            let result = (|| {
                if let Some(dir) = crate::inputs::destination_dir(input, source_root, output_dir)? {
                    output = dir.join(output.file_name().unwrap_or_else(|| output.as_os_str()));
                }
                let output =
                    crate::inputs::apply_output_compression(output, to, output_compression)?;
                Ok(BatchJob {
                    input: input.clone(),
                    output,
                    options: ConvertOptions {
                        to,
                        codec,
                        row_group_size,
                        parquet_jobs: jobs,
                        sheet: Some(selector),
                        csv: csv.clone(),
                        delimited: delimited.clone(),
                        image: image.with_verify(verify),
                        audio: crate::convert::audio_options(),
                        video: crate::convert::video_selection(),
                        frame_rate: crate::convert::frame_rate(),
                        split: None,
                        archive_level: crate::convert::archive_level(),
                        pdf,
                        fail_on_loss: crate::convert::fail_on_loss(),
                        slide_dpi: crate::convert::slide_dpi(),
                        verify_values: crate::verify_level::values(),
                        verify_structure: false,
                        input_stands_alone: false,
                    },
                    format,
                    skip_empty_sheet: !is_image && !is_deck && !is_fonts,
                    fanout: true,
                    mirror_root: source_root.and(output_dir).map(Path::to_path_buf),
                })
            })();
            planned.push((input.clone(), result));
        }
    }

    if planned.is_empty() {
        return Err("No inputs to convert.".to_string());
    }
    Ok(planned)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn convert_all_sheets(
    inputs: &[PathBuf],
    to: Option<TargetFormat>,
    output_compression: Option<OutputCompression>,
    codec: Codec,
    row_group_size: usize,
    jobs: Option<usize>,
    verify: bool,
    csv: CsvOptions,
    delimited: DelimitedOutputOptions,
    image: ImageOptions,
    pdf: iqleb_core::PdfPageOptions,
    output_dir: Option<&Path>,
    source_root: Option<&Path>,
    if_exists: IfExists,
    json: bool,
) -> Result<(), String> {
    let mut shared = iqleb_core::share_archives(&[]);
    let _ =
        iqleb_core::bound_sharing_by_open_files(jobs.unwrap_or_else(|| {
            std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
        }));
    let planned = plan_fanout(
        inputs,
        to,
        output_compression,
        codec,
        row_group_size,
        jobs,
        verify,
        csv,
        delimited,
        image,
        pdf,
        output_dir,
        source_root,
        json,
    )?;
    let widely_split = split_inputs(&planned, SHARED_ARCHIVE_MIN_PARTS);
    shared.share(&widely_split);
    shared.share_workbooks(&split_inputs(&planned, 2));
    let _sqlite = iqleb_core::share_sqlite(&widely_split);
    let formats: Vec<InputFormat> = inputs
        .iter()
        .filter_map(|input| InputFormat::from_path(input).ok())
        .collect();
    let unit = if !formats.is_empty() && formats.iter().all(|format| *format == InputFormat::Mbox) {
        "messages"
    } else if !formats.is_empty()
        && formats
            .iter()
            .all(|format| FanoutPart::for_format(*format) == FanoutPart::Table)
    {
        "tables"
    } else if !formats.is_empty()
        && formats
            .iter()
            .all(|format| format.family() == Family::Image)
    {
        "frames"
    } else if !formats.is_empty()
        && formats
            .iter()
            .all(|format| format.family() == Family::Presentation)
    {
        "slides"
    } else if !formats.is_empty() && formats.iter().all(|format| is_collection(*format)) {
        "fonts"
    } else {
        "sheets"
    };
    execute_batch(
        planned,
        jobs,
        verify,
        if_exists,
        json,
        unit,
        move |converted, skipped| {
            let singular = unit.trim_end_matches('s');
            let converted = format!("{} converted", pluralize(converted as u64, singular, unit));
            if skipped == 0 {
                converted
            } else {
                format!("{converted}, {skipped} skipped")
            }
        },
    )
}

const SHARED_ARCHIVE_MIN_PARTS: usize = 64;

fn split_inputs(
    planned: &[(PathBuf, Result<BatchJob, PlanError>)],
    min_parts: usize,
) -> Vec<PathBuf> {
    let mut parts: Vec<(&PathBuf, usize)> = Vec::new();
    for (input, _) in planned.iter().filter(|(_, plan)| plan.is_ok()) {
        match parts.last_mut() {
            Some((last, count)) if *last == input => *count += 1,
            _ => parts.push((input, 1)),
        }
    }
    parts
        .into_iter()
        .filter(|(_, count)| *count >= min_parts)
        .map(|(input, _)| input.clone())
        .collect()
}

mod pnm_names;
#[cfg(test)]
pub(crate) mod selector_list_tests;
#[cfg(test)]
mod tests;
