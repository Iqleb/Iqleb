use std::path::Path;

use serde::Serialize;
use tauri::Manager;

use iqleb_core::rich_content::PreviewBlock;
use iqleb_core::{
    CsvOptions, IconFit, InputFormat, Inspection, IqlebError, NoteDetail, SheetSelector,
};

use crate::commands::extras::{declared_types, naming_column, ColumnTypeArg};
use crate::commands::options::{parse_sheet, DialectArgs};
use crate::commands::permits::Permits;
use crate::error::{internal_error, AppError};
use crate::inputs::html_tables::Reading;
use crate::known_inputs::KnownInputs;

pub(crate) mod text_reading;
use text_reading::TextReading;

const THUMBNAIL_PERMITS: usize = 4;
static THUMBNAILS: Permits = Permits::new(THUMBNAIL_PERMITS);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub(crate) struct DesktopInspection {
    #[serde(flatten)]
    #[cfg_attr(feature = "ts-export", ts(flatten))]
    inspection: Inspection,
    file_bytes: Option<u64>,
    note_details: Vec<NoteDetail>,
    preview_blocks: Vec<PreviewBlock>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts-export", ts(as = "Option<bool>", optional))]
    preview_truncated: bool,
    #[cfg_attr(feature = "ts-export", ts(type = "string | null", optional))]
    skipped_empty_sheet: Option<String>,
    #[cfg_attr(feature = "ts-export", ts(type = "TextReading | null", optional))]
    text_reading: Option<TextReading>,
}

impl DesktopInspection {
    fn new(path: &Path, mut inspection: Inspection, csv: &CsvOptions) -> Self {
        let (preview_blocks, preview_truncated) = inspection
            .document
            .as_mut()
            .map(|document| {
                (
                    std::mem::take(&mut document.preview_blocks),
                    document.preview_truncated,
                )
            })
            .or_else(|| {
                inspection.pdf.as_mut().map(|pdf| {
                    (
                        std::mem::take(&mut pdf.preview_blocks),
                        pdf.preview_truncated,
                    )
                })
            })
            .unwrap_or_default();
        let text_reading = text_reading::text_reading(path, &inspection, csv);
        if let Ok(declared) = InputFormat::from_path(path) {
            inspection.format = iqleb_core::offered_format(declared, inspection.format);
        }
        DesktopInspection {
            file_bytes: file_bytes(path),
            note_details: std::mem::take(&mut inspection.note_details),
            preview_blocks,
            preview_truncated,
            skipped_empty_sheet: None,
            text_reading,
            inspection,
        }
    }
}

fn file_bytes(path: &Path) -> Option<u64> {
    if crate::inputs::is_bundle_dir(path) {
        return crate::inputs::bundle_dir_bytes(path);
    }
    std::fs::metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .map(|metadata| metadata.len())
}

#[cfg(test)]
thread_local! {
    static ATTEMPTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

const MAX_SHEETS_TRIED: usize = 16;
const SHEET_SCAN_BUDGET_BYTES: u64 = 32 * 1024 * 1024;

fn is_blank_sheet(error: &IqlebError) -> bool {
    error.kind() == "empty-input"
        && error
            .fields()
            .into_iter()
            .any(|(name, value)| name == "detailTag" && value == "sheet-is-empty")
}

fn core_inspection(
    path: &Path,
    selector: Option<&SheetSelector>,
    csv: &CsvOptions,
) -> Result<Inspection, IqlebError> {
    match InputFormat::from_path(path) {
        Ok(InputFormat::Ttc | InputFormat::Otc) => iqleb_core::inspect_collection(path),
        _ => iqleb_core::inspect_with(path, selector, csv),
    }
}

fn open_inspection(
    path: &Path,
    selector: Option<&SheetSelector>,
    csv: &CsvOptions,
) -> Result<DesktopInspection, IqlebError> {
    match core_inspection(path, selector, csv) {
        Ok(inspection) => Ok(DesktopInspection::new(path, inspection, csv)),
        Err(error) if selector.is_none() && is_blank_sheet(&error) => {
            first_sheet_with_data(path, csv).ok_or(error)
        }
        Err(error) => Err(error),
    }
}

fn first_sheet_with_data(path: &Path, csv: &CsvOptions) -> Option<DesktopInspection> {
    let sheets = iqleb_core::sheets(path).ok()?;
    let mut visible = sheets
        .iter()
        .filter(|sheet| sheet.kind.holds_cells() && !sheet.hidden);
    let skipped = visible.next()?.name.clone();
    let _shared = iqleb_core::share_archives(&[path.to_path_buf()]);
    let mut budget = SHEET_SCAN_BUDGET_BYTES;
    visible
        .filter(|sheet| iqleb_core::sheet_may_hold_data(path, &sheet.name, &mut budget))
        .take(MAX_SHEETS_TRIED)
        .find_map(|sheet| {
            #[cfg(test)]
            ATTEMPTS.with(|attempts| attempts.set(attempts.get() + 1));
            let selector = SheetSelector::Name(sheet.name.clone());
            iqleb_core::inspect_with(path, Some(&selector), csv)
                .ok()
                .map(|inspection| DesktopInspection {
                    skipped_empty_sheet: Some(skipped.clone()),
                    ..DesktopInspection::new(path, inspection, csv)
                })
        })
}

pub(crate) fn inspect_recorded(
    known: &KnownInputs,
    path: &Path,
    selector: Option<&SheetSelector>,
    csv: &CsvOptions,
) -> Result<DesktopInspection, AppError> {
    crate::inputs::ensure_single_input(path)?;
    known.record(path);
    open_inspection(path, selector, csv).map_err(AppError::from)
}

pub(crate) fn inspect_declared(
    known: &KnownInputs,
    path: &Path,
    selector: Option<&SheetSelector>,
    mut csv: CsvOptions,
    column_types: Option<Vec<ColumnTypeArg>>,
) -> Result<DesktopInspection, AppError> {
    csv.column_types = declared_types(column_types, path, &csv)?;
    inspect_recorded(known, path, selector, &csv)
        .map_err(|error| naming_column(error, &csv.column_types))
}

pub(crate) fn inspect_tables(
    known: &KnownInputs,
    path: &Path,
    selector: Option<&SheetSelector>,
    csv: &CsvOptions,
) -> Result<DesktopInspection, AppError> {
    let reading = Reading::tables(path)?;
    known.record(path);
    open_inspection(reading.path(), selector, csv)
        .map_err(|error| reading.naming_input(error.into()))
}

#[tauri::command]
pub(crate) async fn inspect_file(
    app: tauri::AppHandle,
    path: String,
    sheet: Option<String>,
    dialect: DialectArgs,
    column_types: Option<Vec<ColumnTypeArg>>,
    html_tables: Option<bool>,
) -> Result<DesktopInspection, AppError> {
    let csv = dialect.into_options()?;
    tauri::async_runtime::spawn_blocking(move || {
        let selector = parse_sheet(sheet);
        let known = app.state::<KnownInputs>();
        let path = Path::new(&path);
        if html_tables.unwrap_or_default() {
            return inspect_tables(&known, path, selector.as_ref(), &csv);
        }
        inspect_declared(&known, path, selector.as_ref(), csv, column_types)
    })
    .await
    .map_err(internal_error)?
}

#[tauri::command]
pub(crate) async fn file_sizes(paths: Vec<String>) -> Result<Vec<Option<u64>>, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        paths
            .iter()
            .map(|path| file_bytes(Path::new(path)))
            .collect()
    })
    .await
    .map_err(internal_error)
}

#[tauri::command]
pub(crate) async fn icon_fits(paths: Vec<String>) -> Result<Vec<Option<IconFit>>, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        paths
            .iter()
            .map(|path| iqleb_core::icon_fit(Path::new(path)))
            .collect()
    })
    .await
    .map_err(internal_error)
}

#[tauri::command]
pub(crate) async fn image_thumbnail(
    path: String,
    frame: Option<usize>,
) -> Result<tauri::ipc::Response, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::inputs::ensure_single_input(Path::new(&path))?;
        THUMBNAILS.run(|| {
            iqleb_core::image_frame_thumbnail(Path::new(&path), frame.unwrap_or(0))
                .map(tauri::ipc::Response::new)
                .map_err(AppError::from)
        })
    })
    .await
    .map_err(internal_error)?
}

#[cfg(test)]
mod column_type_tests;

#[cfg(test)]
mod detected_encoding_tests;

#[cfg(test)]
mod html_tables_tests;

#[cfg(test)]
mod recorded_input_tests;

#[cfg(test)]
mod stage_preview_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod text_reading_tests;

#[cfg(test)]
mod thumbnail_permit_tests;
