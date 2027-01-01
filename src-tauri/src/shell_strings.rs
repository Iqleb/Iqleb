#![cfg_attr(not(windows), allow(dead_code))]

use iqleb_core::rich_content::Diagnostic;

pub(crate) const APP_NAME: &str = "Iqleb";
pub(crate) const FAILURE_TITLE: &str = "Iqleb — conversion failed";

pub(crate) fn partial_title(succeeded: usize, total: usize) -> String {
    format!("{APP_NAME} — {succeeded} of {total} converted")
}

pub(crate) fn converted_to(output_name: &str) -> String {
    format!("Converted to {output_name}")
}

pub(crate) fn converted_count(total: usize) -> String {
    format!("Converted {total} files")
}

pub(crate) fn with_note(body: &str, note: &str) -> String {
    format!("{body}. {note}")
}

pub(crate) fn with_note_count(body: &str, count: usize) -> String {
    format!("{body} with {count} notes")
}

pub(crate) fn with_noted_files(text: &str, noted: usize) -> String {
    format!("{text}, {noted} with notes")
}

pub(crate) fn failed_list(names: &[String]) -> String {
    format!("Failed: {}", names.join(", "))
}

pub(crate) fn and_more(hidden: usize) -> String {
    format!("and {hidden} more")
}

pub(crate) fn all_failed(total: usize, detail: &str) -> String {
    format!("All {total} files failed to convert. {detail}")
}

pub(crate) fn not_tabular_txt(name: &str) -> String {
    format!(
        "{name} doesn't look like tabular data — no delimiter (comma, tab, \
         semicolon or pipe) recurs in its first lines. If it really is \
         data, open it in Iqleb to convert it anyway."
    )
}

pub(crate) fn delimiter_advisory(name: &str, delimiter: &str, own: &str) -> String {
    format!(
        "{name} was read with '{delimiter}' as its delimiter, because '{delimiter}' recurs \
         in its first lines where '{own}', the default for its extension, does not. To split \
         it on '{own}' instead, open it in Iqleb and set '{own}' under Separator in \
         Inspect."
    )
}

pub(crate) fn encoding_advisory(name: &str, encoding: iqleb_core::InputEncoding) -> String {
    format!(
        "{name} was read as {encoding}, the code page its bytes show, because it is not \
         UTF-8. If its text looks wrong, open it in Iqleb and pick its encoding under Text \
         encoding in Inspect."
    )
}

pub(crate) fn extension_delimiter(input: &std::path::Path) -> &'static str {
    match iqleb_core::InputFormat::from_path(input) {
        Ok(iqleb_core::InputFormat::Tsv) => "\\t",
        Ok(iqleb_core::InputFormat::Psv) => "|",
        _ => ",",
    }
}

pub(crate) fn console_ok_line(input: &str, output: &str) -> String {
    format!("ok: {input} -> {output}")
}

pub(crate) fn console_failed_line(input: &str, message: &str) -> String {
    format!("failed: {input}: {message}")
}

pub(crate) fn console_prefix(input: &str) -> String {
    format!("{input}: ")
}

pub(crate) fn console_note_line(prefix: &str, note: &str) -> String {
    format!("note: {prefix}{note}")
}

pub(crate) fn console_warning_line(prefix: &str, warning: &Diagnostic) -> String {
    let page = warning
        .location
        .page
        .map(|page| format!(" page {page}"))
        .unwrap_or_default();
    format!(
        "warning: {prefix}[{}] {}{page}: {}",
        warning.code.as_str(),
        warning.construct,
        warning.message
    )
}

pub(crate) fn console_summary_line(title: &str, body: &str) -> String {
    format!("{title}: {body}")
}

pub(crate) const NO_INPUT_FILES: &str = "No file was given.";
pub(crate) const ONE_FILE_FOR_EXCEL: &str = "Open in Excel takes exactly one file.";
pub(crate) const WORKBOOK_PATH_TOO_LONG: &str = "The workbook is saved, but its path is \
     too long for Excel. Move it to a folder with a shorter path, then open it there.";
pub(crate) const NO_TARGET_FORMAT: &str = "No target format was given.";
pub(crate) const INTERNAL_ERROR: &str = "Iqleb hit an unexpected internal error. \
     Please report this at https://github.com/Iqleb/Iqleb/issues";

pub(crate) const WEBVIEW2_MISSING_TITLE: &str = "Iqleb — WebView2 Runtime missing";
pub(crate) const WEBVIEW2_MISSING_BODY: &str = "Iqleb needs the Microsoft Edge \
     WebView2 Runtime to show its window, and it is not installed for this \
     Windows account. Iqleb has not downloaded anything.\n\nTo install it \
     without a connection on this computer, download the Evergreen Standalone \
     Installer of the WebView2 Runtime from Microsoft on another computer, copy \
     it here and run it. Then start Iqleb again.";
pub(crate) const WEBVIEW2_FAILED_TITLE: &str = "Iqleb — WebView2 Runtime did not start";

pub(crate) fn webview2_failed_body(reason: &str) -> String {
    format!(
        "Iqleb could not open its window. The Microsoft Edge WebView2 Runtime on \
         this computer may be damaged. Iqleb has not downloaded anything.\n\nTo \
         repair it, run the Evergreen Standalone Installer of the WebView2 \
         Runtime from Microsoft. Then start Iqleb again.\n\n{reason}"
    )
}
