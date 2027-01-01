use super::*;

pub(crate) fn non_tabular_warning(path: &str) -> String {
    format!(
        "warning: '{path}' doesn't look like tabular data — no delimiter (comma, tab, semicolon or pipe) recurs in its first lines, so it is read as comma-delimited (a file with no comma becomes a single column); pass --delimiter to choose another."
    )
}

pub(crate) fn delimiter_warning(path: &str, delimiter: &str) -> String {
    format!(
        "warning: '{path}' is split on the default delimiter for its format, but '{delimiter}' is the one that recurs in its first lines — if '{delimiter}' separates its fields, pass --delimiter '{delimiter}'."
    )
}

pub(crate) fn detected_delimiter_note(path: &str, delimiter: &str, own: &str) -> String {
    format!(
        "note: '{path}' is read with '{delimiter}' as its delimiter, because '{delimiter}' recurs in its first lines where '{own}', the default for its extension, does not — pass --delimiter '{own}' to split it on '{own}' instead."
    )
}

pub(crate) fn detected_encoding_note(
    path: &str,
    input: &Path,
    format: InputFormat,
    csv: &CsvOptions,
) -> Option<String> {
    let encoding = iqleb_core::detected_encoding(input, format, csv)?;
    let script = match encoding {
        InputEncoding::Windows1252 => "Western European letters",
        _ => "Arabic",
    };
    let advice = match iqleb_core::encoding_choices(input, format, csv) {
        Some([_, other]) => format!(
            "its letters also fit {}, so if its text looks wrong, pass --input-encoding {}, or the code page that wrote it",
            other.encoding,
            other.encoding.tag()
        ),
        None => "if its text looks wrong, pass --input-encoding with the code page that wrote it"
            .to_owned(),
    };
    Some(format!(
        "note: '{path}' is read as {encoding}, because it is not UTF-8 and its non-ASCII text reads as {script} in {encoding} — {advice}."
    ))
}

pub(crate) fn extension_delimiter(input: &Path) -> &'static str {
    match InputFormat::from_path(input) {
        Ok(InputFormat::Tsv) => "\\t",
        Ok(InputFormat::Psv) => "|",
        _ => ",",
    }
}

pub(crate) fn delimiter_warnings(
    input: &Path,
    format: InputFormat,
    csv: &CsvOptions,
) -> Vec<(NoteKind, String)> {
    let name = input.display().to_string();
    let mut warnings = Vec::new();
    warnings.extend(
        detected_encoding_note(&name, input, format, csv)
            .map(|note| (NoteKind::DetectedEncoding, note)),
    );
    if !iqleb_cli::column_types::is_delimited_text(format) {
        return warnings;
    }
    if iqleb_core::txt_looks_non_tabular(input, csv).unwrap_or(false) {
        warnings.push((NoteKind::NonTabular, non_tabular_warning(&name)));
    }
    if let Ok(Some(delimiter)) = iqleb_core::suggested_delimiter(input, csv) {
        warnings.push((
            NoteKind::SuggestedDelimiter,
            detected_delimiter_note(&name, &delimiter, extension_delimiter(input)),
        ));
    }
    warnings
}

pub(crate) fn prepend_warnings(report: &mut ConvertReport, warnings: Vec<(NoteKind, String)>) {
    let (kinds, texts): (Vec<_>, Vec<_>) = warnings.into_iter().unzip();
    report.notes.splice(0..0, texts);
    report
        .note_details
        .splice(0..0, kinds.into_iter().map(NoteDetail::new));
}

pub(crate) fn conversion_failure(error: &IqlebError) -> String {
    match error {
        IqlebError::WriteFailed {
            detail: Detail::Ours(ours),
            ..
        } if **ours == Ours::OutputNotRegularFile => format!(
            "{error} To send output to a device or pipe, use -o - with a text format such as --to jsonl, and redirect standard output."
        ),
        _ => crate::output::failure_text(error),
    }
}

pub(crate) fn trailing_separator_refusal(output: &Path) -> Option<(IqlebError, String)> {
    if !iqleb_core::output_path_has_trailing_separator(output) {
        return None;
    }
    let error = iqleb_core::validate_output_path(output).err()?;
    let path = output.display().to_string();
    let folder = path.trim_end_matches(['/', '\\']);
    let message = format!(
        "-o '{path}' ends in a path separator, so it names a folder, but -o takes a file. Use --output-dir '{folder}' to choose a folder for converted files."
    );
    Some((error, message))
}

pub(crate) fn reject_trailing_separator_output(
    input: &Path,
    output: &Path,
    json: bool,
) -> Result<(), String> {
    match trailing_separator_refusal(output) {
        None => Ok(()),
        Some((error, message)) => {
            if json {
                print_batch_json(
                    vec![JobResult::failed_core(input, Some(output), &error)
                        .with_error(message.clone())],
                    1,
                );
            }
            Err(message)
        }
    }
}

pub(crate) fn check_verifiable(
    input: &str,
    format: InputFormat,
    to: OutputFormat,
) -> Result<(), String> {
    if let Some(message) = crate::verify_level::target_refusal(to) {
        return Err(message);
    }
    if iqleb_core::structural_output(format, to) {
        return Ok(());
    }
    match format.family() {
        iqleb_core::Family::Tabular if to == OutputFormat::Markdown => {
            Err("--verify can't check a table written as Markdown, so nothing was converted. Convert without --verify.".to_string())
        }
        iqleb_core::Family::Tabular | iqleb_core::Family::Image if to == OutputFormat::Pdf => {
            Err("--verify can't check PDF output, so nothing was converted. Convert without --verify.".to_string())
        }
        iqleb_core::Family::Tabular | iqleb_core::Family::Image => Ok(()),
        family => Err(format!(
            "'{input}' holds {}, and --verify can only re-read tabular output to confirm its row and column counts, compare image output pixels, or check the structure and text order of DOCX output converted from Markdown or PDF and of Markdown output converted from PDF, DOCX, ODT, EPUB, FB2, IPYNB, HTML, RTF or plain text, so nothing was converted. Convert it without --verify.",
            family.label()
        )),
    }
}
