use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

use crate::batch::PlanError;

pub(crate) use iqleb_core::human_bytes;
use iqleb_core::{
    ConvertReport, Detail, DocumentConversionFidelity, DocumentConversionReport, Family,
    ImageReport, InputFormat, IqlebError, Maturity, NoteDetail, NoteKind, Ours, OutputFormat,
};

const STDOUT_OK: u8 = 0;
const STDOUT_CLOSED: u8 = 1;
const STDOUT_FAILED: u8 = 2;

pub(crate) const STDOUT_LOST: &str = "iqleb couldn't write to standard output.";

static STDOUT_STATE: AtomicU8 = AtomicU8::new(STDOUT_OK);

#[cfg(target_os = "linux")]
fn descriptor_one_is_read_only() -> bool {
    std::fs::read_to_string("/proc/self/fdinfo/1")
        .ok()
        .and_then(|info| {
            info.lines()
                .find_map(|line| line.strip_prefix("flags:"))
                .and_then(|flags| u32::from_str_radix(flags.trim(), 8).ok())
        })
        .is_some_and(|flags| flags & 0o3 == 0)
}

#[cfg(not(target_os = "linux"))]
fn descriptor_one_is_read_only() -> bool {
    false
}

fn stdout_read_only() -> bool {
    static READ_ONLY: OnceLock<bool> = OnceLock::new();
    *READ_ONLY.get_or_init(descriptor_one_is_read_only)
}

pub(crate) fn ensure_stdout_writable() -> Result<(), String> {
    if stdout_read_only() {
        Err(STDOUT_LOST.to_string())
    } else {
        Ok(())
    }
}

pub(crate) fn out(line: std::fmt::Arguments<'_>) {
    use std::io::Write;

    if STDOUT_STATE.load(Ordering::Relaxed) != STDOUT_OK {
        return;
    }
    if stdout_read_only() {
        STDOUT_STATE.store(STDOUT_FAILED, Ordering::Relaxed);
        return;
    }
    let line = line.to_string();
    let mut stdout = std::io::stdout().lock();
    if let Err(error) = writeln!(stdout, "{}", crate::inputs::shown(&line)) {
        let state = if error.kind() == std::io::ErrorKind::BrokenPipe {
            STDOUT_CLOSED
        } else {
            STDOUT_FAILED
        };
        let _ =
            STDOUT_STATE.compare_exchange(STDOUT_OK, state, Ordering::Relaxed, Ordering::Relaxed);
    }
}

pub(crate) fn diagnostic(line: std::fmt::Arguments<'_>) {
    use std::io::Write;

    let line = line.to_string();
    let _ = writeln!(std::io::stderr().lock(), "{}", crate::inputs::shown(&line));
}

pub(crate) fn stdout_write_failed_non_epipe() -> bool {
    STDOUT_STATE.load(Ordering::Relaxed) == STDOUT_FAILED
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum JobStatus {
    Converted,
    Skipped,
    Failed,
}

#[derive(Serialize)]
struct NoteEntry {
    kind: NoteKind,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    columns: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<String>,
}

impl From<NoteDetail> for NoteEntry {
    fn from(detail: NoteDetail) -> Self {
        Self {
            kind: detail.kind,
            columns: detail.columns,
            count: detail.count,
            key: detail.key,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct JobResult {
    input: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    inputs: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<String>,
    pub(crate) status: JobStatus,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    replaced: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    rows: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    maturity: Option<Maturity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    document: Option<DocumentConversionReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    verification: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    image: Option<ImageReport>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    sheets: Vec<iqleb_core::SheetReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_kind: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    error_fields: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    notes: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    note_details: Vec<NoteEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    column_types: Option<iqleb_cli::column_types::ColumnTypesReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    provider: Option<iqleb_core::Provider>,
}

impl JobResult {
    pub(crate) fn converted(
        input: &Path,
        output: &Path,
        format: InputFormat,
        to: OutputFormat,
        report: ConvertReport,
    ) -> Self {
        let rows = (report.document.is_none()
            && !matches!(
                format.family(),
                Family::Image
                    | Family::Audio
                    | Family::Presentation
                    | Family::Subtitle
                    | Family::Archive
                    | Family::Video
                    | Family::Font
                    | Family::Model
            ))
        .then_some(report.rows);
        Self {
            status: JobStatus::Converted,
            rows,
            maturity: Some(crate::maturity::maturity_of(format, to)),
            document: report.document,
            verification: report.verification,
            image: report.image,
            sheets: report.sheets,
            notes: report.notes,
            note_details: report.note_details.into_iter().map(Into::into).collect(),
            ..Self::skipped(input, output)
        }
    }

    pub(crate) fn converted_by_addon(input: &Path, output: &Path, report: ConvertReport) -> Self {
        Self {
            status: JobStatus::Converted,
            notes: report.notes,
            note_details: report.note_details.into_iter().map(Into::into).collect(),
            ..Self::skipped(input, output)
        }
    }

    pub(crate) fn with_provider(self, provider: iqleb_core::Provider) -> Self {
        Self {
            provider: Some(provider),
            ..self
        }
    }

    pub(crate) fn with_column_types(
        self,
        column_types: Option<iqleb_cli::column_types::ColumnTypesReport>,
    ) -> Self {
        Self {
            column_types,
            ..self
        }
    }

    pub(crate) fn skipped(input: &Path, output: &Path) -> Self {
        Self {
            input: path_text(input),
            inputs: Vec::new(),
            output: Some(path_text(output)),
            status: JobStatus::Skipped,
            replaced: false,
            rows: None,
            maturity: None,
            document: None,
            verification: None,
            image: None,
            sheets: Vec::new(),
            error: None,
            error_kind: None,
            error_fields: BTreeMap::new(),
            notes: Vec::new(),
            note_details: Vec::new(),
            reason: None,
            column_types: None,
            provider: None,
        }
    }

    pub(crate) fn skipped_with_reason(input: &Path, reason: String) -> Self {
        Self {
            reason: Some(reason),
            output: None,
            ..Self::skipped(input, input)
        }
    }

    pub(crate) fn input(&self) -> &str {
        &self.input
    }

    pub(crate) fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    pub(crate) fn failed(input: &Path, output: Option<&Path>, error: String) -> Self {
        Self {
            output: output.map(path_text),
            status: JobStatus::Failed,
            error: Some(error),
            ..Self::skipped(input, input)
        }
    }

    pub(crate) fn is_loss_refusal(&self) -> bool {
        self.error_kind
            .as_deref()
            .is_some_and(crate::convert::is_loss_refusal)
    }

    pub(crate) fn with_inputs(self, inputs: &[std::path::PathBuf]) -> Self {
        Self {
            inputs: inputs.iter().map(|input| path_text(input)).collect(),
            ..self
        }
    }

    pub(crate) fn with_replaced(self, replaced: bool) -> Self {
        Self { replaced, ..self }
    }

    pub(crate) fn occupied(input: &Path, output: &Path, existing: &Path) -> Self {
        Self {
            error_kind: Some(crate::existing::OUTPUT_EXISTS.to_owned()),
            error_fields: BTreeMap::from([("path".to_owned(), path_text(existing))]),
            ..Self::failed(input, Some(output), crate::existing::refusal(existing))
        }
    }

    pub(crate) fn with_error(self, error: String) -> Self {
        Self {
            error: Some(error),
            ..self
        }
    }

    pub(crate) fn failed_core(input: &Path, output: Option<&Path>, error: &IqlebError) -> Self {
        Self {
            error_kind: Some(error.kind().to_owned()),
            error_fields: error
                .fields()
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value))
                .collect(),
            ..Self::failed(input, output, failure_text(error))
        }
    }
}

fn is_bidi_control(character: char) -> bool {
    matches!(
        character,
        '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}'
    )
}

pub(crate) fn display_text(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\t' => escaped.push_str("\\t"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            control if control.is_control() || is_bidi_control(control) => {
                escaped.push_str(&format!("\\u{{{:X}}}", control as u32));
            }
            other => escaped.push(other),
        }
    }
    escaped
}

#[cfg(unix)]
pub(crate) fn path_text(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;

    if let Some(text) = path.to_str() {
        return text.to_owned();
    }
    let mut text = String::new();
    for chunk in path.as_os_str().as_bytes().utf8_chunks() {
        for character in chunk.valid().chars() {
            if character == '\\' {
                text.push('\\');
            }
            text.push(character);
        }
        for byte in chunk.invalid() {
            text.push_str(&format!("\\x{byte:02x}"));
        }
    }
    text
}

#[cfg(not(unix))]
pub(crate) fn path_text(path: &Path) -> String {
    path.display().to_string()
}

pub(crate) fn display_path(path: &Path) -> String {
    display_text(&path_text(path))
}

pub(crate) fn display_cell(text: &str) -> String {
    let escaped = display_text(text);
    if text.trim().len() == text.len() {
        escaped
    } else {
        format!("\"{escaped}\"")
    }
}

pub(crate) fn pluralize(count: u64, singular: &str, plural: &str) -> String {
    let unit = if count == 1 { singular } else { plural };
    format!("{} {unit}", group_digits(count))
}

fn document_source(format: InputFormat) -> &'static str {
    match format {
        InputFormat::Docx => "DOCX",
        InputFormat::Pdf => "PDF",
        InputFormat::PlainText => "plain-text",
        InputFormat::Html => "HTML",
        InputFormat::Asciidoc => "AsciiDoc",
        InputFormat::Rst => "reStructuredText",
        InputFormat::Epub => "EPUB",
        InputFormat::Fb2 => "FictionBook",
        InputFormat::Odt => "ODT",
        InputFormat::Rtf => "RTF",
        InputFormat::Rtfd => "RTFD",
        InputFormat::TextClipping => "textClipping",
        InputFormat::Ipynb => "Jupyter notebook",
        InputFormat::Eml => "EML",
        InputFormat::Mbox => "MBOX",
        _ => "Markdown",
    }
}

pub(crate) fn failure_text(error: &IqlebError) -> String {
    match error {
        IqlebError::WriteFailed {
            detail: Detail::Ours(ours),
            ..
        } if cfg!(windows) && matches!(**ours, Ours::OutputReplaceRefused { .. }) => format!(
            "{error} On Windows, the file may be open in another program: close it there, then try again."
        ),
        _ => error.to_string(),
    }
}

pub(crate) fn conversion_measure(report: &ConvertReport, format: InputFormat) -> Option<String> {
    let measure = match &report.document {
        Some(document) => match document.fidelity {
            DocumentConversionFidelity::MarkdownSemanticEditable => {
                format!("{} content; semantic/editable", document_source(format))
            }
            DocumentConversionFidelity::HtmlSemanticReadable => {
                format!("{} content; semantic/readable", document_source(format))
            }
            DocumentConversionFidelity::EpubSemanticReadable => {
                format!("{} content; semantic/readable", document_source(format))
            }
            DocumentConversionFidelity::PlainTextFlattened => {
                format!("{} content; flattened plain text", document_source(format))
            }
            DocumentConversionFidelity::ImagePages => format!(
                "{}; one image per page",
                pluralize(document.pages.unwrap_or(0) as u64, "page", "pages")
            ),
            DocumentConversionFidelity::VectorPages => format!(
                "{}; vector drawing",
                pluralize(document.pages.unwrap_or(0) as u64, "page", "pages")
            ),
            DocumentConversionFidelity::VectorAndImagePages => format!(
                "{}; vector drawing and images",
                pluralize(document.pages.unwrap_or(0) as u64, "page", "pages")
            ),
            DocumentConversionFidelity::TablePages => format!(
                "{} on {}",
                pluralize(report.rows, "row", "rows"),
                pluralize(document.pages.unwrap_or(0) as u64, "page", "pages")
            ),
            DocumentConversionFidelity::SlidePages => format!(
                "{} on {}",
                pluralize(report.rows, "slide", "slides"),
                pluralize(document.pages.unwrap_or(0) as u64, "page", "pages")
            ),
            DocumentConversionFidelity::PositionedSlides => format!(
                "{}; one slide per page, text and pictures only, no editable master or layout",
                pluralize(document.pages.unwrap_or(0) as u64, "page", "pages")
            ),
            DocumentConversionFidelity::ReflowedEditable => {
                let measure = match document.pages {
                    Some(pages) => pluralize(pages as u64, "page", "pages"),
                    None => format!("{} content", document_source(format)),
                };
                format!("{measure}; reflowed/editable")
            }
        },
        None if format.family() == Family::Audio => return None,
        None if format.family() == Family::Archive => return None,
        None if format.family() == Family::Video => return None,
        None if format.family() == Family::Presentation => return None,
        None if format.family() == Family::Font => return None,
        None if format.family() == Family::Model => return None,
        None if format.family() == Family::Image => {
            let image = report.image.as_ref()?;
            format!(
                "{}×{} px, JPEG quality {}",
                image.width, image.height, image.quality
            )
        }
        None if format.family() == Family::Subtitle => pluralize(report.rows, "cue", "cues"),
        None if report.sheets.len() > 1 => format!(
            "{} on {}",
            pluralize(report.rows, "row", "rows"),
            pluralize(report.sheets.len() as u64, "sheet", "sheets")
        ),
        None => pluralize(report.rows, "row", "rows"),
    };
    Some(measure)
}

pub(crate) fn verified_suffix(report: &ConvertReport) -> String {
    match report.verification {
        Some("structural") => " ✓ verified (structural only)".to_string(),
        Some("counts") => " ✓ verified".to_string(),
        Some(level) => format!(" ✓ verified ({level})"),
        None => " ✓ verified".to_string(),
    }
}

pub(crate) fn conversion_suffix(report: &ConvertReport, format: InputFormat) -> String {
    conversion_measure(report, format)
        .map(|measure| format!(" ({measure})"))
        .unwrap_or_default()
}

pub(crate) fn print_report_advisories(report: &ConvertReport, input: Option<&Path>) {
    for line in report_advisories(report, input) {
        diagnostic(format_args!("{line}"));
    }
}

pub(crate) fn report_advisories(report: &ConvertReport, input: Option<&Path>) -> Vec<String> {
    let prefix = input
        .map(|path| format!("{}: ", display_path(path)))
        .unwrap_or_default();
    let mut lines: Vec<String> = report
        .notes
        .iter()
        .map(|note| format!("note: {prefix}{}", display_text(note)))
        .collect();
    let Some(document) = &report.document else {
        return lines;
    };
    for item in &document.diagnostics {
        let location = item
            .location
            .page
            .map(|page| format!(" page {page}"))
            .unwrap_or_default();
        lines.push(format!(
            "warning: {prefix}[{}] {}{location}: {}",
            item.code.as_str(),
            display_text(&item.construct),
            display_text(&item.message)
        ));
    }
    lines
}

const SUMMARY_SCHEMA_VERSION: u32 = 1;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BatchSummary {
    schema_version: u32,
    total: usize,
    converted: usize,
    skipped: usize,
    failed: usize,
    results: Vec<JobResult>,
}

pub(crate) fn print_batch_json(results: Vec<JobResult>, total: usize) {
    let converted = results
        .iter()
        .filter(|r| r.status == JobStatus::Converted)
        .count();
    let skipped = results
        .iter()
        .filter(|r| r.status == JobStatus::Skipped)
        .count();
    let failed = results
        .iter()
        .filter(|r| r.status == JobStatus::Failed)
        .count();
    let summary = BatchSummary {
        schema_version: SUMMARY_SCHEMA_VERSION,
        total,
        converted,
        skipped,
        failed,
        results,
    };
    match serde_json::to_string_pretty(&summary) {
        Ok(rendered) => out(format_args!("{rendered}")),
        Err(error) => diagnostic(format_args!(
            "could not serialize conversion summary: {error}"
        )),
    }
}

pub(crate) fn json_aware<T>(
    result: Result<T, String>,
    json: bool,
    input: &Path,
    output: Option<&Path>,
) -> Result<T, String> {
    result.inspect_err(|error| {
        if json {
            print_batch_json(vec![JobResult::failed(input, output, error.clone())], 1);
        }
    })
}

pub(crate) fn json_aware_plan<T>(
    result: Result<T, PlanError>,
    json: bool,
    input: &Path,
    output: Option<&Path>,
) -> Result<T, String> {
    result.map_err(|error| {
        if json {
            print_batch_json(vec![error.failed(input, output)], 1);
        }
        error.to_string()
    })
}

pub(crate) fn group_digits(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests;
