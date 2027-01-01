use std::ffi::OsString;
use std::path::Path;

use iqleb_core::OutputFormat;

use super::notify::SystemNotifier;
use crate::inputs::saving::Saving;
use crate::inputs::Reservation;
use crate::shell_common::{
    console_report, deliver, map_parallel, parse_inputs, parse_to, shell_convert_options,
    summarize, BatchSummary, Converted, FileOutcome,
};
use crate::shell_strings as strings;

fn convert_one(input: &Path, output: &Reservation, to: OutputFormat) -> FileOutcome {
    let output = match output {
        Ok(output) => output,
        Err(error) => {
            return FileOutcome {
                input: input.to_path_buf(),
                result: Err(error.message.clone()),
            }
        }
    };
    if let Err(error) = crate::inputs::ensure_regular_input(input) {
        return FileOutcome {
            input: input.to_path_buf(),
            result: Err(error.to_string()),
        };
    }
    let options = shell_convert_options(to);
    if !crate::shell_common::is_prose_document(input, &options.csv, to)
        && matches!(
            iqleb_core::txt_looks_non_tabular(input, &options.csv),
            Ok(true)
        )
    {
        return FileOutcome {
            input: input.to_path_buf(),
            result: Err(strings::not_tabular_txt(
                &crate::shell_common::file_name_or_path(input),
            )),
        };
    }

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let name = crate::shell_common::file_name_or_path(input);
        let encoding = iqleb_core::InputFormat::from_path(input)
            .ok()
            .and_then(|format| iqleb_core::detected_encoding(input, format, &options.csv))
            .map(|encoding| strings::encoding_advisory(&name, encoding));
        let delimiter = iqleb_core::suggested_delimiter(input, &options.csv)
            .ok()
            .flatten()
            .map(|delimiter| {
                strings::delimiter_advisory(&name, &delimiter, strings::extension_delimiter(input))
            });
        let advisory: Vec<String> = encoding.into_iter().chain(delimiter).collect();
        let converted = crate::publish::convert_reserved(
            input,
            output.path(),
            &options,
            &iqleb_core::ConversionCancellation::new(),
            |_| {},
        );
        (advisory, converted)
    }));

    let result = match result {
        Ok((advisory, Ok(report))) => Ok(Converted {
            output: output.path().to_path_buf(),
            notes: advisory.into_iter().chain(report.notes).collect(),
            warnings: report
                .document
                .map(|document| document.diagnostics)
                .unwrap_or_default(),
        }),
        Ok((advisory, Err(e))) => Err(std::iter::once(e.to_string())
            .chain(advisory)
            .collect::<Vec<_>>()
            .join("\n")),
        Err(_) => Err(strings::INTERNAL_ERROR.to_string()),
    };
    FileOutcome {
        input: input.to_path_buf(),
        result,
    }
}

fn fail_arguments(body: &str) -> bool {
    let summary = BatchSummary {
        title: strings::APP_NAME.to_string(),
        body: body.to_string(),
        all_ok: false,
    };
    deliver(&summary, &SystemNotifier);
    console_report(
        &[],
        &summary,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    );
    false
}

pub fn convert_silent(args: &[OsString]) -> bool {
    let inputs = parse_inputs(args);
    if inputs.is_empty() {
        return fail_arguments(strings::NO_INPUT_FILES);
    }
    let Some(to) = parse_to(args) else {
        return fail_arguments(strings::NO_TARGET_FORMAT);
    };

    let planned = match Saving::default().files(inputs, to) {
        Ok(planned) => planned,
        Err(error) => return fail_arguments(&error.message),
    };
    let outcomes = map_parallel(&planned, |(input, output)| convert_one(input, output, to));
    let summary = summarize(&outcomes);
    deliver(&summary, &SystemNotifier);
    console_report(
        &outcomes,
        &summary,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    );
    summary.all_ok
}

#[cfg(test)]
mod encoding_tests;
#[cfg(test)]
mod prose_txt_tests;

#[cfg(test)]
mod tests;
