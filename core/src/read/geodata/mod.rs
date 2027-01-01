use std::fs::File;
use std::io::Read;
use std::path::Path;

use super::dimensions::{counted, group_digits};
use super::guard::{check_zip_expansion, expansion_ceiling, Budget, Charge};
use super::sqlite::resolve_table;
use super::BatchSource;
use crate::format::{Sheet, SheetKind, SheetSelector};
use crate::note::{Note, NoteDetail, NoteKind};
use crate::{Detail, InputFormat, IqlebError};

mod geojson;
pub(crate) mod geopackage;
mod gpx;
mod kml;
mod kmz;
pub(crate) mod model;
pub(crate) mod shapefile;
mod sniff;
mod table;
mod wkb;
pub(crate) mod wkt;
mod xml;

#[cfg(test)]
mod kmz_tests;
#[cfg(test)]
mod tests;

pub(crate) use sniff::is_geojson;
pub(crate) use table::{geometry_schema, CRS_KEY, FEATURE_ID_KEY, GEOMETRY_COLUMN, SPARSE_KEY};

pub(crate) const CRS84: &str = "OGC:CRS84";

const MEMORY_FACTOR: u64 = 32;
const FOLDER_COPIES: u64 = 3;

#[derive(Default)]
pub(crate) struct Report {
    pub(crate) features: u64,
    pub(crate) vertices: u64,
    pub(crate) null_geometries: u64,
    pub(crate) elevations_dropped: u64,
    pub(crate) m_dropped: u64,
    pub(crate) orphan_rings: u64,
    dropped: Vec<(&'static str, u64)>,
    ignored: Vec<(&'static str, u64)>,
}

impl Report {
    pub(crate) fn note_dropped(&mut self, dropped: model::Dropped) {
        self.elevations_dropped += dropped.z;
        self.m_dropped += dropped.m;
    }

    pub(crate) fn count_ignored(&mut self, label: &'static str, count: u64) {
        if count > 0 {
            self.ignored.push((label, count));
        }
    }

    pub(crate) fn count_dropped_by(&mut self, label: &'static str, count: u64) {
        if count == 0 {
            return;
        }
        match self.dropped.iter_mut().find(|(name, _)| *name == label) {
            Some((_, total)) => *total += count,
            None => self.dropped.push((label, count)),
        }
    }
}

pub(crate) struct Parsed {
    pub(crate) table: table::Table,
    pub(crate) report: Report,
}

impl Parsed {
    fn new(table: table::Table, vertices: model::Vertices, mut report: Report) -> Self {
        report.features = table.len() as u64;
        report.vertices = vertices.count;
        Self { table, report }
    }
}

fn label(format: InputFormat) -> &'static str {
    match format {
        InputFormat::Geojson => "GeoJSON",
        InputFormat::Gpx => "GPX",
        InputFormat::Kml => "KML",
        InputFormat::Shapefile => "Shapefile",
        InputFormat::Geopackage => "GeoPackage",
        _ => "KMZ",
    }
}

fn invalid(path: &Path, format: InputFormat, detail: impl ToString) -> IqlebError {
    invalid_detail(path, format, Detail::foreign(detail))
}

fn refused(path: &Path, format: InputFormat, detail: impl ToString) -> IqlebError {
    invalid_detail(path, format, Detail::read_refused(detail))
}

fn invalid_detail(path: &Path, format: InputFormat, detail: Detail) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name(format!("a {} file", label(format))),
        detail,
    }
}

fn check_not_blank(path: &Path, bytes: &[u8]) -> Result<(), IqlebError> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::None,
        });
    }
    Ok(())
}

fn read_bytes(path: &Path, file: File, len: u64, budget: &Budget) -> Result<Vec<u8>, IqlebError> {
    let mut bytes = Vec::new();
    let _charge = budget.reserve("geodata document", len.saturating_mul(MEMORY_FACTOR))?;
    std::io::copy(&mut file.take(len), &mut bytes).map_err(|e| IqlebError::io(path, e))?;
    check_not_blank(path, &bytes)?;
    Ok(bytes)
}

enum Loaded {
    Single(Parsed),
    Gpx(gpx::Document),
}

fn load(path: &Path, format: InputFormat) -> Result<Loaded, IqlebError> {
    let budget = Budget::for_conversion(path);
    let file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
    let len = file.metadata().map_err(|e| IqlebError::io(path, e))?.len();
    let fail = |detail: String| refused(path, format, detail);
    if format == InputFormat::Kmz {
        let ceiling = expansion_ceiling(len);
        check_zip_expansion(path, ceiling)?;
        let (root, unlinked) = kmz::read(path, file, ceiling, &budget)?;
        let _names = charge_folder_names(&budget, &root)?;
        return kml::parse(root)
            .map(|mut parsed| {
                parsed
                    .report
                    .count_dropped_by("unlinked KML files", unlinked);
                Loaded::Single(parsed)
            })
            .map_err(fail);
    }
    let bytes = read_bytes(path, file, len, &budget)?;
    let _charge = budget.reserve(
        "geodata document tree",
        (bytes.len() as u64).saturating_mul(MEMORY_FACTOR),
    )?;
    match format {
        InputFormat::Geojson => geojson::parse(&bytes)
            .map(Loaded::Single)
            .map_err(|detail| invalid_detail(path, format, detail)),
        InputFormat::Gpx => xml::parse(&bytes)
            .and_then(gpx::read)
            .map(Loaded::Gpx)
            .map_err(fail),
        _ => {
            let root = xml::parse(&bytes).map_err(fail)?;
            let _names = charge_folder_names(&budget, &root)?;
            kml::parse(root).map(Loaded::Single).map_err(fail)
        }
    }
}

fn charge_folder_names(budget: &Budget, root: &xml::Node) -> Result<Charge, IqlebError> {
    budget.reserve(
        "geodata folder names",
        kml::repeated_folder_bytes(root, 0).saturating_mul(FOLDER_COPIES),
    )
}

pub(crate) fn table_names(path: &Path, format: InputFormat) -> Result<Vec<Sheet>, IqlebError> {
    let names = match load(path, format)? {
        Loaded::Gpx(document) => document.tables(),
        Loaded::Single(_) => Vec::new(),
    };
    Ok(names
        .into_iter()
        .map(|name| Sheet {
            name: name.to_owned(),
            kind: SheetKind::Worksheet,
            hidden: false,
        })
        .collect())
}

fn choose(
    path: &Path,
    names: &[String],
    selector: Option<&SheetSelector>,
) -> Result<String, IqlebError> {
    if names.is_empty() {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::None,
        });
    }
    resolve_table(names, selector)
}

pub(crate) fn resolve(
    path: &Path,
    format: InputFormat,
    selector: Option<&SheetSelector>,
) -> Result<String, IqlebError> {
    let names: Vec<String> = table_names(path, format)?
        .into_iter()
        .map(|sheet| sheet.name)
        .collect();
    choose(path, &names, selector)
}

pub(crate) fn open(
    path: &Path,
    format: InputFormat,
    selector: Option<&SheetSelector>,
) -> Result<BatchSource, IqlebError> {
    let mut chosen_note = None;
    let mut parsed = match load(path, format)? {
        Loaded::Single(parsed) => parsed,
        Loaded::Gpx(document) => {
            let names: Vec<String> = document.tables().iter().map(|n| (*n).to_owned()).collect();
            let chosen = choose(path, &names, selector)?;
            if selector.is_none() {
                let kinds = names.iter().filter(|name| *name != gpx::TRACK_POINTS);
                chosen_note = Note::sheet_chosen(&chosen, kinds.count() - 1, "table");
            }
            let mut parsed = document
                .table(&chosen)
                .map_err(|detail| refused(path, format, detail))?;
            if selector.is_none() && chosen == gpx::TRACKS {
                parsed.report.count_dropped_by(
                    "track point values (the track_points table gives each point a row of its own; --table track_points on the command line)",
                    document.track_point_values(),
                );
            }
            parsed
        }
    };
    parsed.report.count_dropped_by(
        "further values for an attribute the feature already has",
        parsed.table.lost_repeats,
    );
    let schema = parsed.table.schema(CRS84);
    let note = Note::combine(
        report_notes(label(format), CRS84, &parsed.report)
            .into_iter()
            .chain(chosen_note)
            .collect(),
    );
    let rows = parsed.table.len() as u64;
    let path_text = path.to_path_buf();
    let batches = parsed
        .table
        .batches(schema.clone())
        .map(move |batch| batch.map_err(|e| IqlebError::read(&path_text, e)));
    Ok(BatchSource {
        schema,
        total_rows: Some(rows),
        bytes_read: None,
        batches: Box::new(batches),
        note,
        metadata_stats: None,
    })
}

pub(crate) fn report_notes(label: &str, crs: &str, r: &Report) -> Vec<Note> {
    let vertices = format!(
        "{} {}",
        group_digits(r.vertices),
        if r.vertices == 1 {
            "vertex"
        } else {
            "vertices"
        }
    );
    let mut text = format!(
        "{label} file read as {} with {vertices}; the coordinate system is {crs}, which is never applied; of the table outputs only Arrow IPC and Parquet keep it, as the 'crs' metadata of the geometry column",
        counted(r.features, "feature"),
    );
    match r.null_geometries {
        0 => {}
        1 => text.push_str("; 1 feature has no geometry and holds an empty geometry cell"),
        n => text.push_str(&format!(
            "; {} features have no geometry and hold an empty geometry cell",
            group_digits(n)
        )),
    }
    match r.orphan_rings {
        0 => {}
        1 => text.push_str("; 1 ring without an outer ring was read as a polygon of its own"),
        n => text.push_str(&format!(
            "; {} rings without an outer ring were read as polygons of their own",
            group_digits(n)
        )),
    }
    for (what, count) in &r.ignored {
        text.push_str(&format!("; {} {what} ignored", group_digits(*count)));
    }
    let mut notes = vec![Note::new(
        text,
        NoteDetail {
            key: Some(crs.to_owned()),
            count: Some(r.null_geometries),
            ..NoteDetail::new(NoteKind::GeodataReport)
        },
    )];
    let mut lost: Vec<String> = r
        .dropped
        .iter()
        .map(|(label, count)| format!("{} {label}", group_digits(*count)))
        .collect();
    if r.elevations_dropped > 0 {
        lost.push(format!(
            "{} elevations on geometries whose vertices do not all carry one",
            group_digits(r.elevations_dropped)
        ));
    }
    if r.m_dropped > 0 {
        lost.push(format!(
            "{} M values on geometries whose vertices do not all carry one",
            group_digits(r.m_dropped)
        ));
    }
    if !lost.is_empty() {
        let total =
            r.dropped.iter().map(|(_, c)| c).sum::<u64>() + r.elevations_dropped + r.m_dropped;
        notes.push(Note::new(
            format!("not carried into the table: {}", lost.join(", ")),
            NoteDetail {
                count: Some(total),
                ..NoteDetail::new(NoteKind::GeodataDropped)
            },
        ));
    }
    notes
}
