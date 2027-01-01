use super::archive::inspect_archive_file;
use super::audio::inspect_audio;
use super::document::inspect_document;
use super::font::inspect_font_file;
use super::image::inspect_image;
use super::model::inspect_model_file;
use super::presentation::inspect_presentation;
use super::sample::sample_once;
use super::subtitle::inspect_subtitle;
use super::video::inspect_video;
use super::{ColumnInfo, Inspection};
use crate::format::{CsvOptions, Family, InputFormat, Sheet, SheetSelector};
use crate::note::split_notes;
use crate::stats::{StatsScope, StatsSource};
use crate::{read, IqlebError};
use std::path::Path;

pub fn inspect(input: &Path, sheet: Option<&SheetSelector>) -> Result<Inspection, IqlebError> {
    inspect_with(input, sheet, &CsvOptions::default())
}

pub fn inspect_with(
    input: &Path,
    sheet: Option<&SheetSelector>,
    csv: &CsvOptions,
) -> Result<Inspection, IqlebError> {
    let format = InputFormat::from_path(input)?;
    read::refuse_empty_file(input)?;
    let format = crate::sniff::refine_format(input, format, csv)?;

    match format.family() {
        Family::Image => return inspect_image(input, format, sheet),
        Family::Document => return inspect_document(input, format, csv),
        Family::Archive => return inspect_archive_file(input, format),
        Family::Font => return inspect_font_file(input, format),
        Family::Model => return inspect_model_file(input, format),
        Family::Audio => return inspect_audio(input, format),
        Family::Video => return inspect_video(input, format),
        Family::Subtitle => {
            let encoding = crate::read::csv::text_encoding(input, format, csv);
            return inspect_subtitle(input, format, encoding);
        }
        Family::Presentation => return inspect_presentation(input, format),
        Family::Tabular => {}
    }
    let sheets = read::sheets(input, format)?;
    let sheet_names = sheets
        .iter()
        .filter(|sheet| sheet.kind.holds_cells())
        .map(|sheet| sheet.name.clone())
        .collect();
    let recoverable = matches!(
        format,
        InputFormat::Csv
            | InputFormat::Tsv
            | InputFormat::Psv
            | InputFormat::Txt
            | InputFormat::Json
            | InputFormat::Jsonl
    );
    let mut late = crate::read::csv::LateColumns::default();
    let sampled = loop {
        match sample_once(input, format, sheet, csv, &late.forced) {
            Ok(sampled) => break sampled,
            Err(e) => {
                if recoverable && late.absorb(&e, |_| true) {
                    continue;
                }
                return Err(e);
            }
        }
    };

    let (notes, note_details) = split_notes(sampled.note.into_iter().chain(
        crate::read::csv::fallback_notes((input, format), csv, &late),
    ));

    let (stats_scope, stats) = match sampled.metadata_stats {
        Some((columns, gaps)) => (
            StatsScope {
                source: StatsSource::Metadata,
                rows: sampled.row_count.unwrap_or(0),
                complete: true,
                gaps,
            },
            columns,
        ),
        None => (
            StatsScope {
                source: StatsSource::Scan,
                rows: sampled.scanned_rows,
                complete: sampled.scanned_all,
                gaps: None,
            },
            sampled.scan_stats,
        ),
    };
    let columns = sampled
        .columns
        .into_iter()
        .enumerate()
        .map(|(idx, (name, ui_type, arrow_type))| ColumnInfo {
            name,
            ui_type,
            arrow_type,

            stats: stats.get(idx).cloned().unwrap_or_default(),
        })
        .collect();

    Ok(Inspection {
        columns,
        row_count: sampled.row_count,
        sample: sampled.sample,
        sheet_names,
        inspected_sheet: inspected_sheet(input, format, &sheets, sheet)?,
        looks_non_tabular: crate::sniff::txt_looks_non_tabular(input, csv)?,
        suggested_delimiter: crate::sniff::suggested_delimiter(input, csv)?,
        notes,
        note_details,
        stats_scope,
        ..Inspection::empty(format, Family::Tabular)
    })
}

fn inspected_sheet(
    input: &Path,
    format: InputFormat,
    sheets: &[Sheet],
    selector: Option<&SheetSelector>,
) -> Result<Option<String>, IqlebError> {
    match format {
        InputFormat::Sqlite => {
            let names: Vec<String> = sheets.iter().map(|sheet| sheet.name.clone()).collect();
            read::sqlite::resolve_table(&names, selector).map(Some)
        }
        InputFormat::Icalendar => read::people::icalendar_table(input, selector).map(Some),
        InputFormat::Xpt => read::xpt::resolve(input, selector).map(Some),
        InputFormat::Xml => read::xml_records::resolve(input, selector).map(Some),
        InputFormat::HtmlTables => read::html_tables::resolve(input, selector).map(Some),
        InputFormat::Gpx => read::geodata::resolve(input, format, selector).map(Some),
        InputFormat::Geopackage => read::geodata::geopackage::resolve(input, selector).map(Some),
        _ if format.is_workbook() => read::excel::resolve_sheet(input, sheets, selector).map(Some),
        _ => Ok(None),
    }
}
