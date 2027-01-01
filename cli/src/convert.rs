use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::{LazyLock, OnceLock};

use iqleb_cli::{OutputCompression, TargetFormat};
use iqleb_core::{
    ConversionCancellation, CsvOptions, Family, FanoutPart, InputFormat, OutputFormat,
    SheetSelector,
};

mod args;

pub(crate) use args::ConvertArgs;

use crate::batch::convert_many;
use crate::existing::IfExists;
use crate::fanout::convert_all_sheets;
use crate::inputs::{exclude_generated, expand_inputs_outside, mirror_root};
use crate::options::{csv_options, delimited_output_options, image_options, pdf_options};
use crate::piping::convert_piped;
use crate::single::{
    conversion_target, convert_one, explicit_target, reject_trailing_separator_output,
};

pub(crate) static CANCELLATION: LazyLock<ConversionCancellation> =
    LazyLock::new(ConversionCancellation::new);

static FAIL_ON_LOSS: AtomicBool = AtomicBool::new(false);

static AUDIO: OnceLock<iqleb_core::audio::AudioOptions> = OnceLock::new();

static VIDEO: OnceLock<iqleb_core::video::VideoSelection> = OnceLock::new();

static SPLIT: OnceLock<Option<iqleb_core::TableSplit>> = OnceLock::new();

static FRAME_RATE: OnceLock<Option<f64>> = OnceLock::new();

const NO_ARCHIVE_LEVEL: u8 = u8::MAX;

static ARCHIVE_LEVEL: AtomicU8 = AtomicU8::new(NO_ARCHIVE_LEVEL);

const NO_SLIDE_DPI: u32 = 0;

static SLIDE_DPI: AtomicU32 = AtomicU32::new(NO_SLIDE_DPI);

pub(crate) fn set_slide_dpi(dpi: Option<u32>) {
    SLIDE_DPI.store(dpi.unwrap_or(NO_SLIDE_DPI), Ordering::Relaxed);
}

pub(crate) fn slide_dpi() -> Option<u32> {
    match SLIDE_DPI.load(Ordering::Relaxed) {
        NO_SLIDE_DPI => None,
        dpi => Some(dpi),
    }
}

static KEEP_PARTIAL: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_keep_partial(keep: bool) {
    KEEP_PARTIAL.store(keep, Ordering::Relaxed);
}

pub(crate) fn keep_partial() -> bool {
    KEEP_PARTIAL.load(Ordering::Relaxed)
}

pub(crate) fn audio_options() -> iqleb_core::audio::AudioOptions {
    AUDIO.get().copied().unwrap_or_default()
}

pub(crate) fn video_selection() -> iqleb_core::video::VideoSelection {
    VIDEO.get().copied().unwrap_or_default()
}

pub(crate) fn split() -> Option<iqleb_core::TableSplit> {
    SPLIT.get().cloned().flatten()
}

pub(crate) fn frame_rate() -> Option<f64> {
    FRAME_RATE.get().copied().flatten()
}

pub(crate) fn archive_level() -> Option<u32> {
    match ARCHIVE_LEVEL.load(Ordering::Relaxed) {
        NO_ARCHIVE_LEVEL => None,
        level => Some(u32::from(level)),
    }
}

pub(crate) fn fail_on_loss() -> bool {
    FAIL_ON_LOSS.load(Ordering::Relaxed)
}

pub(crate) const CANCELLED_EXIT_CODE: u8 = 130;

const REFUSED_EXIT_CODE: u8 = 3;

static REFUSED_FOR_LOSS: AtomicBool = AtomicBool::new(false);

pub(crate) fn is_loss_refusal(error_kind: &str) -> bool {
    error_kind == "fidelity-loss"
}

pub(crate) fn record_loss_refusal(refused: bool) {
    REFUSED_FOR_LOSS.store(refused, Ordering::Relaxed);
}

pub(crate) fn failure_exit_code() -> u8 {
    if CANCELLATION.is_cancelled() {
        CANCELLED_EXIT_CODE
    } else if REFUSED_FOR_LOSS.load(Ordering::Relaxed)
        && !crate::output::stdout_write_failed_non_epipe()
    {
        REFUSED_EXIT_CODE
    } else {
        1
    }
}

pub(crate) fn cancel_on_interrupt() {
    let _ = iqleb_core::keep_ignored_hangup(|| {
        ctrlc::set_handler(|| {
            if CANCELLATION.is_cancelled() {
                iqleb_core::remove_live_addon_folders();
                iqleb_core::remove_live_claims();
                crate::inputs::remove_created_dirs();
                std::process::exit(i32::from(CANCELLED_EXIT_CODE));
            }
            CANCELLATION.cancel();
        })
    });
}

pub(crate) fn can_convert_any(
    inputs: &[PathBuf],
    to: Option<TargetFormat>,
    verify: bool,
    csv: &CsvOptions,
) -> bool {
    let formats: Vec<InputFormat> = inputs
        .iter()
        .filter_map(|input| {
            let format = InputFormat::from_path(input).ok()?;
            Some(
                crate::refine::refined_format(input, format, csv, explicit_target(to, None))
                    .unwrap_or(format),
            )
        })
        .collect();
    let verifiable = formats.iter().all(|format| {
        matches!(format.family(), Family::Tabular | Family::Image)
            || iqleb_core::structural_output(*format, OutputFormat::Docx)
            || iqleb_core::structural_output(*format, OutputFormat::Markdown)
    });
    (!verify || verifiable)
        && formats
            .iter()
            .any(|format| conversion_target(*format, to, None).is_ok())
}

fn fanout_unit(input: &std::path::Path) -> Option<(&'static str, &'static str)> {
    let format = InputFormat::from_path(input).ok()?;
    if format.family() == Family::Image {
        Some(("--page", "frame/page"))
    } else if format.is_workbook() {
        Some(("--sheet", "sheet"))
    } else if format == InputFormat::Mbox {
        Some(("--message", "message"))
    } else if matches!(format, InputFormat::Ttc | InputFormat::Otc) {
        Some(("--page", "member"))
    } else if FanoutPart::for_format(format) == FanoutPart::Table {
        Some(("--table", "table"))
    } else {
        None
    }
}

fn all_output_conflict(inputs: &[PathBuf]) -> String {
    let units: Vec<_> = inputs.iter().map(|input| fanout_unit(input)).collect();
    match units.first() {
        Some(Some((flag, unit))) if units.iter().all(|other| *other == units[0]) => {
            format!("'all' for {flag} writes one file per {unit}, so it can't be combined with -o/--output.")
        }
        _ => "'all' writes one file per frame, page, sheet or table, so it can't be combined with -o/--output.".to_string(),
    }
}

fn writes_pdf(to: Option<TargetFormat>, output: Option<&std::path::Path>, combine: bool) -> bool {
    if combine {
        return crate::combine::combine_target(to.map(OutputFormat::from), output)
            == OutputFormat::Pdf;
    }
    match to {
        Some(to) => OutputFormat::from(to) == OutputFormat::Pdf,
        None => output
            .and_then(std::path::Path::extension)
            .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf")),
    }
}

fn split_refusal(
    option: &str,
    inputs: &[PathBuf],
    to: Option<TargetFormat>,
    output: Option<&std::path::Path>,
    from: Option<&str>,
) -> Option<String> {
    if explicit_target(to, output) != Some(OutputFormat::Xlsx) {
        return Some(format!(
            "{option} only applies to Excel output; pass --to xlsx, or -o with an .xlsx name."
        ));
    }
    let named_pdf = from.and_then(InputFormat::from_token) == Some(InputFormat::Pdf);
    (named_pdf
        || inputs
            .iter()
            .any(|input| InputFormat::from_path(input) == Ok(InputFormat::Pdf)))
    .then(|| {
        format!(
            "{option} does not apply to a PDF, whose tables are already written one to a sheet."
        )
    })
}

pub(crate) fn run(args: ConvertArgs) -> Result<(), String> {
    let ConvertArgs {
        inputs,
        output,
        output_compression,
        output_dir,
        source_root,
        to,
        codec,
        row_group_size,
        jobs,
        sheet,
        verify,
        fail_on_loss,
        overwrite,
        skip_existing,
        json,
        delimiter,
        quote,
        escape,
        comment,
        no_header,
        all_strings,
        input_encoding,
        fixed_widths,
        output_delimiter,
        output_no_header,
        line_ending,
        quality,
        lossless,
        strip_metadata,
        png_preset,
        max_size,
        svg_size,
        audio,
        video_stream,
        audio_stream,
        frame_rate,
        archive_level,
        page_size,
        margin,
        orientation,
        no_repeat_header,
        split_sheets,
        split_rows,
        split_by,
        svg_pdf,
        combine,
        from,
        dry_run,
        column_types,
    } = args;
    cancel_on_interrupt();
    FAIL_ON_LOSS.store(fail_on_loss, Ordering::Relaxed);
    let _ = AUDIO.set(audio);
    let _ = VIDEO.set(iqleb_core::video::VideoSelection {
        video_stream,
        audio_stream,
    });
    let _ = FRAME_RATE.set(frame_rate);
    let split_option = match (&split_rows, &split_by) {
        (Some(_), _) => Some("--split-rows"),
        (_, Some(_)) => Some("--split-by"),
        _ => None,
    };
    let _ = SPLIT.set(
        split_rows
            .map(iqleb_core::TableSplit::Rows)
            .or(split_by.map(iqleb_core::TableSplit::Column)),
    );
    ARCHIVE_LEVEL.store(archive_level.unwrap_or(NO_ARCHIVE_LEVEL), Ordering::Relaxed);
    let csv = CsvOptions {
        column_types,
        fixed_widths,
        ..csv_options(
            delimiter,
            quote,
            escape,
            comment,
            no_header,
            all_strings,
            input_encoding,
        )?
    };
    let delimited = delimited_output_options(output_delimiter, output_no_header, line_ending)?;
    let image = image_options(quality, lossless, strip_metadata, png_preset, max_size)?
        .with_svg_size(
            svg_size
                .as_deref()
                .map(iqleb_cli::values::svg_size)
                .transpose()?,
        );
    let pdf_target = writes_pdf(to, output.as_deref(), combine);
    for (given, message) in [
        (
            page_size.is_some() || margin.is_some(),
            "--page-size and --margin only apply to PDF output; pass --to pdf, or -o with a .pdf name.",
        ),
        (
            orientation.is_some() || no_repeat_header || split_sheets,
            "--orientation, --no-repeat-header and --split-sheets only apply to PDF output; pass --to pdf, or -o with a .pdf name.",
        ),
        (
            svg_pdf.is_some(),
            "--svg-pdf only applies to PDF output; pass --to pdf, or -o with a .pdf name.",
        ),
    ] {
        if given && !pdf_target {
            return Err(crate::inputs::refuse_options(
                message.to_string(),
                &inputs,
                output.as_deref(),
                json && !dry_run,
            ));
        }
    }
    if let Some(option) = split_option {
        if let Some(message) =
            split_refusal(option, &inputs, to, output.as_deref(), from.as_deref())
        {
            return Err(crate::inputs::refuse_options(
                message,
                &inputs,
                output.as_deref(),
                json && !dry_run,
            ));
        }
    }
    let pdf = pdf_options(page_size, margin, orientation, no_repeat_header, svg_pdf)?;

    let stdin_input = inputs.len() == 1 && inputs[0].as_os_str() == "-";
    let output_is_dash = output
        .as_deref()
        .is_some_and(|path| path.as_os_str() == "-");
    let stdout_output = output_is_dash || (stdin_input && output.is_none());
    if combine {
        crate::combine::reject_combine_conflicts(
            to.map(OutputFormat::from),
            stdin_input || stdout_output || inputs.iter().any(|path| path.as_os_str() == "-"),
            output.as_deref(),
            output_compression.is_some_and(OutputCompression::is_compressed),
        )?;
    }
    if inputs.iter().any(|path| path.as_os_str() == "-") && !stdin_input {
        return Err("stdin ('-') must be the only input.".to_string());
    }
    let from_ext = from;
    if stdin_input && from_ext.is_none() {
        return Err(
            "reading from stdin ('-') needs --from to name the input format (there's no extension to sniff)."
                .to_string(),
        );
    }

    let token_only = from_ext.as_deref().is_some_and(|raw| {
        !iqleb_core::INPUT_EXTENSIONS
            .iter()
            .any(|extension| extension.eq_ignore_ascii_case(raw))
    });
    if from_ext.is_some() && !stdin_input && !token_only {
        return Err(crate::inputs::refuse_options(
            "--from only applies when reading from stdin ('-').".to_string(),
            &inputs,
            output.as_deref(),
            json && !dry_run,
        ));
    }

    let typed_sheet = sheet.clone();
    let sheet = sheet.map(|raw| crate::inputs::parse_selector(&raw, &inputs));
    if split_sheets && !matches!(sheet, Some(SheetSelector::All)) {
        return Err(crate::inputs::refuse_options(
            "--split-sheets only applies with --sheet all.".to_string(),
            &inputs,
            output.as_deref(),
            json && !dry_run,
        ));
    }
    let fans_out =
        matches!(sheet, Some(SheetSelector::All)) && (!pdf_target || split_sheets) && !combine;
    if let Some(option) = split_option.filter(|_| fans_out) {
        return Err(crate::inputs::refuse_options(
            format!("{option} can't be combined with 'all', which already writes one file per sheet or table. Pass one name or index."),
            &inputs,
            output.as_deref(),
            json && !dry_run,
        ));
    }
    let resolve_after_staging = typed_sheet
        .clone()
        .filter(|typed| stdin_input && fans_out && typed != "all");
    if dry_run {
        crate::plan::refuse_unsupported(stdin_input || stdout_output)?;
    }
    if fans_out && (stdin_input || stdout_output) && resolve_after_staging.is_none() {
        if let Some(message) = crate::piping::nothing_to_select(&inputs, from_ext.as_deref()) {
            return Err(message);
        }
        return Err(crate::piping::fan_out_refusal(
            typed_sheet.as_deref().unwrap_or("all"),
            &[],
        ));
    }
    if json && (stdin_input || stdout_output) {
        return Err("--json can't be combined with stdin/stdout piping.".to_string());
    }
    if output_dir.is_some() && (stdin_input || stdout_output) {
        return Err("--output-dir can't be combined with stdin/stdout piping.".to_string());
    }
    if fail_on_loss && stdout_output {
        return Err("--fail-on-loss can't be combined with writing to stdout.".to_string());
    }
    if (overwrite || skip_existing) && stdout_output {
        return Err(
            "--overwrite/--skip-existing can't be combined with writing to stdout.".to_string(),
        );
    }
    if stdout_output && output_compression.is_some_and(OutputCompression::is_compressed) {
        return Err(
            "--output-compression can't be used when writing compressed data to stdout."
                .to_string(),
        );
    }
    if stdin_input {
        if let Some(output) = output.as_deref() {
            reject_trailing_separator_output(&inputs[0], output, json)?;
        }
    }
    crate::addon::refuse_other_than_files(
        &inputs,
        stdin_input || stdout_output,
        combine,
        fans_out,
    )?;
    let source_root = source_root.as_deref().map(mirror_root).transpose()?;
    let mut inputs = if stdin_input {
        inputs
    } else {
        expand_inputs_outside(inputs, output_dir.as_deref())?
    };
    if let (Some(_), Some(dir)) = (&source_root, &output_dir) {
        inputs = exclude_generated(inputs, dir)?;
    }

    let (inputs, from_ext, _aliases) = match from_ext.as_deref() {
        Some(token) if !stdin_input => {
            let (aliases, guard) = crate::inputs::alias_inputs(
                inputs,
                token,
                output.is_some() || output_dir.is_some(),
            )?;
            (aliases, None, Some(guard))
        }
        _ => (inputs, from_ext, None),
    };
    let _created_dirs = crate::inputs::CreatedDirs;
    if let Some(dir) = output_dir.as_ref().filter(|_| {
        !dry_run
            && (can_convert_any(&inputs, to, verify, &csv) || crate::addon::may_convert(&inputs))
    }) {
        crate::inputs::create_output_dir(dir)?;
    }

    let if_exists = IfExists::from_flags(overwrite, skip_existing);
    if stdin_input || stdout_output {
        return convert_piped(
            inputs,
            from_ext,
            output,
            output_compression,
            stdout_output,
            to,
            codec,
            row_group_size,
            jobs,
            sheet,
            resolve_after_staging,
            verify,
            csv,
            delimited.clone(),
            image,
            pdf,
            if_exists,
        );
    }

    if let (true, Some(output)) = (combine, output.clone()) {
        let target = crate::combine::combine_target(to.map(OutputFormat::from), Some(&output));
        if dry_run {
            return crate::plan::run_combine(&inputs, &output, target, image, if_exists, json);
        }
        return crate::combine::run(crate::combine::CombineRequest {
            inputs,
            output,
            target,
            sheet,
            image,
            pdf,
            if_exists,
            json,
        });
    }

    if fans_out {
        if output.is_some() {
            return Err(all_output_conflict(&inputs));
        }
        if dry_run {
            return crate::plan::run_fanout(
                &inputs,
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
                output_dir.as_deref(),
                source_root.as_deref(),
                if_exists,
                json,
            );
        }
        return convert_all_sheets(
            &inputs,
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
            output_dir.as_deref(),
            source_root.as_deref(),
            if_exists,
            json,
        );
    }
    if dry_run {
        return crate::plan::run(
            &inputs,
            output.as_deref(),
            to,
            output_compression,
            codec,
            row_group_size,
            sheet.as_ref(),
            jobs,
            verify,
            &csv,
            &delimited,
            image,
            pdf,
            output_dir.as_deref(),
            source_root.as_deref(),
            if_exists,
            json,
        );
    }
    if let (None, [input]) = (&source_root, inputs.as_slice()) {
        return convert_one(
            input,
            output,
            to,
            output_compression,
            codec,
            row_group_size,
            jobs,
            sheet,
            verify,
            csv,
            delimited,
            image,
            pdf,
            output_dir.as_deref(),
            if_exists,
            json,
        );
    }
    if output.is_some() {
        return Err(
            "-o/--output needs a single input; with several inputs each output is written next to its input"
                .to_string(),
        );
    }
    convert_many(
        &inputs,
        to,
        output_compression,
        codec,
        row_group_size,
        sheet,
        jobs,
        verify,
        csv,
        delimited,
        image,
        pdf,
        output_dir.as_deref(),
        source_root.as_deref(),
        if_exists,
        json,
    )
}

#[cfg(test)]
mod tests;
