use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use arrow::array::Array;
use serde_json::Value;

use super::Destination;
use crate::format::OutputFormat;
use crate::note::{Note, NoteDetail, NoteKind};
use crate::progress::{Progress, ProgressThrottle};
use crate::read::dimensions::group_digits;
use crate::read::geodata::model::{Geometry, Vertices};
use crate::read::geodata::{wkt, CRS84, CRS_KEY, GEOMETRY_COLUMN, SPARSE_KEY};
use crate::read::BatchSource;
use crate::{Detail, IqlebError};

mod geojson;
mod gpx;
mod kml;
mod names;
mod typed;
mod xml;

#[cfg(test)]
mod tests;

pub(crate) struct Row {
    pub(crate) geometry: Option<Geometry>,
    pub(crate) cells: Vec<(String, Value)>,
}

#[derive(Default)]
pub(crate) struct Tally {
    pub(crate) rows: u64,
    pub(crate) without_geometry: u64,
    pub(crate) dropped_m: u64,
    pub(crate) dropped_text: u64,
    pub(crate) dropped_rows: u64,
    pub(crate) changed_names: u64,
    pub(crate) renumbered: u64,
}

fn label(to: OutputFormat) -> &'static str {
    match to {
        OutputFormat::Geojson => "GeoJSON",
        OutputFormat::Gpx => "GPX",
        OutputFormat::Kml => "KML",
        _ => "KMZ",
    }
}

fn refusal(display: &Path, to: OutputFormat, detail: impl ToString) -> IqlebError {
    IqlebError::InvalidData {
        path: display.display().to_string(),
        expected: Detail::name(format!("features a {} file can hold", label(to))),
        detail: Detail::output_refused(detail),
    }
}

fn is_wgs84(crs: &str) -> bool {
    crs == CRS84 || crs == "EPSG:4326" || (crs.starts_with("GEOGCS[") && has_wgs84_datum(crs))
}

fn has_wgs84_datum(crs: &str) -> bool {
    let Some((_, rest)) = crs.split_once("DATUM[\"") else {
        return false;
    };
    let datum = rest.split('"').next().unwrap_or_default().replace(' ', "_");
    let name = datum.trim_start_matches("D_");
    !name.ends_with("Sphere")
        && ["WGS_1984", "WGS_84", "WGS84", "World_Geodetic_System_1984"]
            .iter()
            .any(|wgs84| name.starts_with(wgs84))
}

fn check_crs(source: &BatchSource, input: &Path, to: OutputFormat) -> Result<(), IqlebError> {
    let field = source
        .schema
        .fields()
        .first()
        .filter(|field| field.name() == GEOMETRY_COLUMN)
        .ok_or_else(|| {
            refusal(
                input,
                to,
                format!("the table has no '{GEOMETRY_COLUMN}' column, so there is nothing to place on a map"),
            )
        })?;
    let crs = field
        .metadata()
        .get(CRS_KEY)
        .map(String::as_str)
        .unwrap_or("undefined");
    if is_wgs84(crs) {
        Ok(())
    } else {
        Err(refusal(
            input,
            to,
            format!(
                "the geometry is in the coordinate system {crs}; {} holds only WGS 84 longitude and latitude, and Iqleb never reprojects",
                label(to)
            ),
        ))
    }
}

pub(crate) fn for_each_row<F: FnMut(Progress)>(
    source: BatchSource,
    input: &Path,
    to: OutputFormat,
    progress: &mut ProgressThrottle<F>,
    tally: &mut Tally,
    mut each: impl FnMut(Row) -> Result<(), IqlebError>,
) -> Result<(), IqlebError> {
    let columns: Vec<(String, bool)> = source
        .schema
        .fields()
        .iter()
        .map(|field| {
            let writes_null =
                to == OutputFormat::Geojson && !field.metadata().contains_key(SPARSE_KEY);
            (field.name().clone(), writes_null)
        })
        .collect();
    let mut vertices = Vertices::default();
    for batch in source.batches {
        let batch = batch?;
        for row in 0..batch.num_rows() {
            tally.rows += 1;
            let geometry = match batch
                .column(0)
                .as_any()
                .downcast_ref::<arrow::array::StringArray>()
            {
                Some(texts) if !texts.is_null(row) => Some(
                    wkt::parse(texts.value(row), &mut vertices).map_err(|detail| {
                        refusal(input, to, format!("row {}: {detail}", tally.rows))
                    })?,
                ),
                _ => None,
            };
            if geometry.is_none() {
                tally.without_geometry += 1;
            }
            let mut cells = Vec::new();
            for (column, (name, writes_null)) in columns.iter().enumerate().skip(1) {
                let value = super::json::cell_to_json(&batch, column, row, input)?;
                if *writes_null || !value.is_null() {
                    cells.push((name.clone(), value));
                }
            }
            each(Row { geometry, cells })?;
        }
        progress.add(batch.num_rows() as u64);
    }
    Ok(())
}

pub(crate) fn create(dest: Destination<'_>) -> Result<File, IqlebError> {
    crate::claim::create_staged(dest.path).map_err(|e| IqlebError::write_error(dest.display, e))
}

pub(crate) fn io(dest: Destination<'_>) -> impl Fn(std::io::Error) -> IqlebError + '_ {
    move |e| IqlebError::write_foreign(dest.display, e)
}

pub(crate) fn write<F: FnMut(Progress)>(
    to: OutputFormat,
    source: BatchSource,
    input: &Path,
    dest: Destination<'_>,
    progress: &mut ProgressThrottle<F>,
) -> Result<Vec<Note>, IqlebError> {
    check_crs(&source, input, to)?;
    let mut tally = Tally::default();
    let file = create(dest)?;
    let mut out = BufWriter::new(file);
    match to {
        OutputFormat::Geojson => {
            geojson::write(source, input, dest, &mut out, progress, &mut tally)?
        }
        OutputFormat::Gpx => gpx::write(source, input, dest, &mut out, progress, &mut tally)?,
        OutputFormat::Kml => {
            kml::write_document(source, input, dest, &mut out, progress, &mut tally, to)?;
            finish(&mut out, dest)?
        }
        _ => kml::write_kmz(
            source,
            input,
            dest,
            out,
            progress,
            &mut tally,
            kml::KMZ_DOCUMENT_BYTES,
        )?,
    }
    Ok(notes(to, &tally))
}

pub(crate) fn finish(out: &mut BufWriter<File>, dest: Destination<'_>) -> Result<(), IqlebError> {
    out.flush().map_err(io(dest))
}

fn notes(to: OutputFormat, tally: &Tally) -> Vec<Note> {
    let mut lost = Vec::new();
    if tally.dropped_m > 0 {
        lost.push(format!(
            "{} M values, which {} cannot hold",
            group_digits(tally.dropped_m),
            label(to)
        ));
    }
    if tally.renumbered > 0 {
        lost.push(format!(
            "{} track and segment values, which {} holds only as positions counted from 0",
            group_digits(tally.renumbered),
            label(to)
        ));
    }
    if tally.dropped_text > 0 {
        lost.push(format!(
            "{} characters that XML cannot hold",
            group_digits(tally.dropped_text)
        ));
    }
    if tally.dropped_rows > 0 {
        lost.push(format!(
            "{} rows without a geometry that {} can hold",
            group_digits(tally.dropped_rows),
            label(to)
        ));
    }
    if tally.changed_names > 0 {
        lost.push(format!(
            "the exact names of {} columns, because an XML element cannot have them (each got a similar name)",
            group_digits(tally.changed_names)
        ));
    }
    if lost.is_empty() {
        return Vec::new();
    }
    vec![Note::new(
        format!("not written to the {} file: {}", label(to), lost.join(", ")),
        NoteDetail {
            count: Some(
                tally.dropped_m
                    + tally.dropped_text
                    + tally.dropped_rows
                    + tally.changed_names
                    + tally.renumbered,
            ),
            ..NoteDetail::new(NoteKind::GeodataDropped)
        },
    )]
}
