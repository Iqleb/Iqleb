use std::fs::File;
use std::io::BufRead;
use std::path::Path;

use quick_xml::events::attributes::{AttrError, Attribute};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader as XmlReader;
use quick_xml::XmlVersion;

use super::ods_text::{check_ods_text, OdsSheetText, OdsTextScan};
use super::{
    charge_ods, group_digits, human_bytes, ods_budget, reject_if_ods_load_oversized, OdsLoad,
    MAX_EXCEL_COLUMNS, MAX_EXCEL_ROWS,
};
use crate::read::excel::ods_stream::{
    buffered, stopped, Bounded, Checked, Mode, Rewriter, Status, Stop,
};
use crate::read::excel::{damaged_package, ods_growth_refused, ods_rewrite_cap};
use crate::read::guard::{declared_size_damaged, Budget};
use crate::{Detail, IqlebError, Ours, SheetMeasure};

pub(crate) fn check_ods_document(path: &Path, memory_budget: u64) -> Result<(), IqlebError> {
    let ceiling = ods_content_ceiling(memory_budget);
    if !ods_content_present(path, ceiling)? {
        return Ok(());
    }
    let (sheets, texts) = streamed(path, ceiling)?;
    let budget = ods_budget(path, memory_budget);
    check_ods_sheets(&sheets, &budget, memory_budget)?;
    let texts = texts.map_err(|error| refused_scan(path, error))?;
    check_ods_text(&sheets, texts, &budget, memory_budget)
}

pub(super) fn check_ods_sheets(
    sheets: &[OdsSheetExtent],
    budget: &Budget,
    memory_budget: u64,
) -> Result<(), IqlebError> {
    let path = budget.path();
    let mut held = Vec::new();
    let mut document_cells = 0_u64;
    for (name, (rows, columns)) in sheets {
        let load = OdsLoad {
            cells: (*rows).saturating_mul(*columns),
            ..OdsLoad::default()
        };
        reject_if_ods_load_oversized(path, name, load, SheetMeasure::Declares, memory_budget)?;
        if *rows > u64::from(MAX_EXCEL_ROWS) || *columns > MAX_EXCEL_COLUMNS {
            return Err(IqlebError::InvalidData {
                path: path.display().to_string(),
                expected: Detail::ours(Ours::ExcelWritableSpreadsheet),
                detail: Detail::ours(Ours::OdsCellOutsideGrid {
                    sheet: name.clone(),
                    columns: group_digits(MAX_EXCEL_COLUMNS),
                    rows: group_digits(u64::from(MAX_EXCEL_ROWS)),
                }),
            });
        }
        document_cells = document_cells.saturating_add(load.cells);
        held.push(charge_ods(
            budget,
            "workbook (all sheets)",
            document_cells,
            load.size(),
            SheetMeasure::Declares,
            memory_budget,
        )?);
    }
    Ok(())
}

pub(crate) const ODS_SCAN_BYTES: u64 = 64 * 1024 * 1024;

pub(crate) const ODS_CONTENT_MEMORY_FACTOR: u64 = 2;

pub(crate) const ODS_CONTENT_MAX_BYTES: u64 = u32::MAX as u64;

pub(crate) fn ods_content_ceiling(memory_budget: u64) -> u64 {
    (memory_budget / ODS_CONTENT_MEMORY_FACTOR).clamp(ODS_SCAN_BYTES, ODS_CONTENT_MAX_BYTES)
}

#[derive(Debug)]
pub(super) enum OdsScanError {
    Ours(String),
    Library(String),
}

impl OdsScanError {
    pub(super) fn ours(sentence: &str) -> Self {
        Self::Ours(sentence.to_string())
    }

    pub(super) fn library(error: impl ToString) -> Self {
        Self::Library(error.to_string())
    }
}

pub(super) type OdsSheetExtent = (String, (u64, u64));

fn ods_content_present(path: &Path, ceiling: u64) -> Result<bool, IqlebError> {
    let file = File::open(path).map_err(|error| IqlebError::read(path, error))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| IqlebError::read(path, error))?;
    let entry = match archive.by_name("content.xml") {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Ok(false),
        Err(error) => return Err(IqlebError::read(path, format!("content.xml: {error}"))),
    };
    if entry.size() > ceiling {
        return Err(
            if declared_size_damaged(
                entry.compression(),
                entry.compressed_size(),
                entry.size(),
                ceiling,
            ) {
                damaged_package(path)
            } else {
                ods_content_over_limit(path, ceiling)
            },
        );
    }
    Ok(true)
}

fn streamed(path: &Path, ceiling: u64) -> Result<Scanned, IqlebError> {
    let file = File::open(path).map_err(|error| IqlebError::read(path, error))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| IqlebError::read(path, error))?;
    let (mut result, mut stop) = pass(path, &mut archive, ceiling, true)?;
    if matches!(stop, Some(Stop::Rewrite)) {
        (result, stop) = pass(path, &mut archive, ceiling, false)?;
    }
    match stop {
        Some(Stop::Over) => Err(ods_content_over_limit(path, ceiling)),
        Some(Stop::Growth { input, cap }) => Err(ods_growth_refused(path, ceiling, input, cap)),
        Some(Stop::Utf8(message) | Stop::Input(message)) => {
            Err(IqlebError::read(path, format!("content.xml: {message}")))
        }
        Some(Stop::Rewrite) | None => result.map_err(|error| refused_scan(path, error)),
    }
}

fn refused_scan(path: &Path, error: OdsScanError) -> IqlebError {
    match error {
        OdsScanError::Ours(sentence) => IqlebError::read_ours(
            path,
            format!("content.xml: {sentence}"),
            Detail::ods_refused,
        ),
        OdsScanError::Library(message) => IqlebError::read(path, format!("content.xml: {message}")),
    }
}

type Pass = (Result<Scanned, OdsScanError>, Option<Stop>);

fn pass(
    path: &Path,
    archive: &mut zip::ZipArchive<File>,
    ceiling: u64,
    canonical: bool,
) -> Result<Pass, IqlebError> {
    let entry = archive
        .by_name("content.xml")
        .map_err(|error| IqlebError::read(path, format!("content.xml: {error}")))?;
    let size = entry.size();
    let status = Status::default();
    let source = Bounded::new(entry, ceiling, status.clone());
    let result = if canonical {
        let mut rewriter = Rewriter::new(
            source,
            Mode::Rename,
            size,
            ods_rewrite_cap(ceiling),
            status.clone(),
        );
        parsed(Checked::new(&mut rewriter, status.clone()), &status)
    } else {
        parsed(Checked::new(buffered(source), status.clone()), &status)
    };
    Ok((result, stopped(&status)))
}

fn parsed(mut xml: impl BufRead, status: &Status) -> Result<Scanned, OdsScanError> {
    let result = ods_sheets_and_texts(&mut xml as &mut dyn BufRead);
    if result.is_err() && status.borrow().is_none() {
        let _ = std::io::copy(&mut xml, &mut std::io::sink());
    }
    result
}

fn ods_content_over_limit(path: &Path, ceiling: u64) -> IqlebError {
    IqlebError::NeedsMemory {
        path: path.display().to_string(),
        detail: Detail::ods_refused(format!(
            "content.xml is larger than the {} ODS dimension pre-flight limit, so Iqleb can't safely estimate the sheet size",
            human_bytes(ceiling)
        )),
    }
}

#[derive(Default)]
struct OdsRowExtent {
    repeat: u64,
    columns: u64,
    pending_empty_columns: u64,
    has_values: bool,
}

struct OdsTableExtent {
    name: String,
    rows: u64,
    columns: u64,
    pending_empty_rows: u64,
    row: Option<OdsRowExtent>,
}

impl OdsTableExtent {
    fn new(name: String) -> Self {
        Self {
            name,
            rows: 0,
            columns: 0,
            pending_empty_rows: 0,
            row: None,
        }
    }

    fn finish_row(&mut self) -> Result<(), OdsScanError> {
        let row = self
            .row
            .take()
            .ok_or_else(|| OdsScanError::ours("table row ended without a start"))?;
        if row.has_values {
            self.rows = self
                .rows
                .saturating_add(self.pending_empty_rows)
                .saturating_add(row.repeat);
            self.pending_empty_rows = 0;
            self.columns = self.columns.max(row.columns);
        } else {
            self.pending_empty_rows = self.pending_empty_rows.saturating_add(row.repeat);
        }
        Ok(())
    }

    fn add_cell(&mut self, tag: &Attributes) -> Result<(), OdsScanError> {
        let row = self
            .row
            .as_mut()
            .ok_or_else(|| OdsScanError::ours("table cell appeared outside a row"))?;
        let repeat = tag.repeat_count("table:number-columns-repeated")?;
        if ods_cell_has_value(tag)? {
            row.columns = row
                .columns
                .saturating_add(row.pending_empty_columns)
                .saturating_add(repeat);
            row.pending_empty_columns = 0;
            row.has_values = true;
        } else {
            row.pending_empty_columns = row.pending_empty_columns.saturating_add(repeat);
        }
        Ok(())
    }
}

pub(super) type Scanned = (Vec<OdsSheetExtent>, Result<Vec<OdsSheetText>, OdsScanError>);

pub(super) fn ods_sheets_and_texts(xml: impl BufRead) -> Result<Scanned, OdsScanError> {
    let mut sheets = OdsSheetScan::default();
    let mut texts = Ok(OdsTextScan::default());
    scan(xml, |event, attributes| {
        sheets.event(event, attributes)?;
        if let Ok(scan) = &mut texts {
            if let Err(error) = scan.event(event, attributes) {
                texts = Err(error);
            }
        }
        Ok(())
    })?;
    Ok((sheets.finish()?, texts.map(|scan| scan.sheets)))
}

pub(super) fn scan(
    xml: impl BufRead,
    mut visit: impl FnMut(&Event, &Attributes) -> Result<(), OdsScanError>,
) -> Result<(), OdsScanError> {
    let mut reader = XmlReader::from_reader(xml);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let event = reader
            .read_event_into(&mut buf)
            .map_err(OdsScanError::library)?;
        let attributes = match &event {
            Event::Eof => return Ok(()),
            Event::Start(tag) | Event::Empty(tag)
                if SCANNED_ELEMENTS.contains(&tag.local_name().as_ref()) =>
            {
                Attributes::of(tag)
            }
            _ => Attributes::default(),
        };
        visit(&event, &attributes)?;
    }
}

#[derive(Default)]
pub(super) struct OdsSheetScan {
    sheets: Vec<OdsSheetExtent>,
    table: Option<OdsTableExtent>,
}

impl OdsSheetScan {
    pub(super) fn event(
        &mut self,
        event: &Event,
        attributes: &Attributes,
    ) -> Result<(), OdsScanError> {
        let empty = matches!(event, Event::Empty(_));
        match event {
            Event::Start(tag) | Event::Empty(tag) if tag.local_name().as_ref() == "table" => {
                if self.table.is_some() {
                    return Err(OdsScanError::ours(
                        "nested table elements are not supported",
                    ));
                }
                let name = attributes
                    .value("table:name")?
                    .ok_or_else(|| OdsScanError::ours("table is missing its name"))?;
                if empty {
                    self.sheets.push((name, (0, 1)));
                } else {
                    self.table = Some(OdsTableExtent::new(name));
                }
            }
            Event::End(tag) if tag.local_name().as_ref() == "table" => {
                if let Some(table) = self.table.take() {
                    if table.row.is_some() {
                        return Err(OdsScanError::ours("table ended before its row"));
                    }
                    self.sheets
                        .push((table.name, (table.rows, table.columns.max(1))));
                }
            }
            Event::Start(tag) | Event::Empty(tag) => {
                let Some(table) = &mut self.table else {
                    return Ok(());
                };
                match tag.local_name().as_ref() {
                    "table-row" => {
                        if table.row.is_some() {
                            return Err(OdsScanError::ours("nested table rows are not supported"));
                        }
                        table.row = Some(OdsRowExtent {
                            repeat: attributes.row_repeat_count()?,
                            ..OdsRowExtent::default()
                        });
                        if empty {
                            table.finish_row()?;
                        }
                    }
                    "table-cell" | "covered-table-cell" => table.add_cell(attributes)?,
                    _ => {}
                }
            }
            Event::End(tag) if tag.local_name().as_ref() == "table-row" => {
                if let Some(table) = &mut self.table {
                    table.finish_row()?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn finish(self) -> Result<Vec<OdsSheetExtent>, OdsScanError> {
        match self.table {
            Some(_) => Err(OdsScanError::ours(
                "content.xml ended before the table was complete",
            )),
            None => Ok(self.sheets),
        }
    }
}

const SCANNED_ELEMENTS: [&str; 5] = [
    "table",
    "table-row",
    "table-cell",
    "covered-table-cell",
    "s",
];

const SCANNED_ATTRIBUTES: [&str; 11] = [
    "table:name",
    "table:number-columns-repeated",
    "table:number-rows-repeated",
    "table:formula",
    "text:c",
    "office:value-type",
    "office:value",
    "office:string-value",
    "office:date-value",
    "office:time-value",
    "office:boolean-value",
];

#[derive(Default)]
pub(super) struct Attributes<'a> {
    kept: Vec<Attribute<'a>>,
    error: Option<AttrError>,
}

impl<'a> Attributes<'a> {
    fn of(tag: &'a BytesStart<'_>) -> Self {
        let mut attributes = Self::default();
        for attribute in tag.attributes() {
            match attribute {
                Ok(attribute) => {
                    if SCANNED_ATTRIBUTES.contains(&attribute.key.as_ref()) {
                        attributes.kept.push(attribute);
                    }
                }
                Err(error) => {
                    attributes.error = Some(error);
                    break;
                }
            }
        }
        attributes
    }

    pub(super) fn value(&self, name: &str) -> Result<Option<String>, OdsScanError> {
        debug_assert!(SCANNED_ATTRIBUTES.contains(&name));
        match (
            self.kept.iter().find(|kept| kept.key.as_ref() == name),
            &self.error,
        ) {
            (Some(kept), _) => kept
                .normalized_value(XmlVersion::Explicit1_0)
                .map(|value| Some(value.into_owned()))
                .map_err(OdsScanError::library),
            (None, Some(error)) => Err(OdsScanError::library(error)),
            (None, None) => Ok(None),
        }
    }

    pub(super) fn repeat_count(&self, name: &str) -> Result<u64, OdsScanError> {
        self.value(name)?.map_or(Ok(1), |value| {
            value.parse::<u64>().map_err(OdsScanError::library)
        })
    }

    pub(super) fn row_repeat_count(&self) -> Result<u64, OdsScanError> {
        match self.repeat_count("table:number-rows-repeated")? {
            0 => Err(OdsScanError::ours(
                "number-rows-repeated must be at least 1",
            )),
            repeat => Ok(repeat),
        }
    }
}

fn ods_cell_has_value(tag: &Attributes) -> Result<bool, OdsScanError> {
    for name in [
        "office:value-type",
        "office:value",
        "office:string-value",
        "office:date-value",
        "office:time-value",
        "office:boolean-value",
        "table:formula",
    ] {
        if let Some(value) = tag.value(name)? {
            if name == "office:value-type" || !value.is_empty() {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
