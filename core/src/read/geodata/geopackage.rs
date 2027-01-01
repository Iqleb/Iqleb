use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use arrow::array::{Array, ArrayRef, BinaryArray, RecordBatch, StringBuilder};
use arrow::datatypes::SchemaRef;
use rusqlite::types::ValueRef;
use rusqlite::{ffi, Connection, Row};

mod blob;

use super::model::Vertices;
use super::{geometry_schema, report_notes, Report, GEOMETRY_COLUMN};
use crate::cancel::{self, ConversionCancellation};
use crate::format::{Sheet, SheetKind, SheetSelector};
use crate::note::Note;
use crate::read::guard::{charged_repeat, Budget, Charge};
use crate::read::sqlite::{self, resolve_table, shared_catalog, with_metadata};
use crate::read::BatchSource;
use crate::{Detail, IqlebError};

const MAX_OBJECTS: usize = 60_000;
const SCAN_CHECK_INTERVAL: u64 = 4_096;
const EXPANSION: u64 = 12;
const NAME_COPIES: u64 = 2;
const NAME_STAGE: &str = "GeoPackage names";
const TEXT_STAGE: &str = "GeoPackage geometry text";
const CORE_TABLES: [&str; 5] = [
    "gpkg_contents",
    "gpkg_geometry_columns",
    "gpkg_spatial_ref_sys",
    "gpkg_tile_matrix",
    "gpkg_tile_matrix_set",
];

fn refuse(path: &Path, detail: impl ToString) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("a GeoPackage"),
        detail: Detail::read_refused(detail),
    }
}

#[derive(Clone)]
struct Feature {
    table: String,
    column: String,
    srs_id: i64,
}

#[derive(Default)]
struct Catalog {
    is_geopackage: bool,
    overfull: Option<&'static str>,
    has_reference_systems: bool,
    features: Vec<Feature>,
    tiles: u64,
    attributes: u64,
    other_contents: u64,
    unlisted: u64,
    unreadable_features: u64,
    extension_tables: u64,
    rtree_indexes: u64,
}

#[cfg(test)]
std::thread_local! {
    static MATCH_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn count_match_step() {
    #[cfg(test)]
    MATCH_STEPS.with(|steps| steps.set(steps.get() + 1));
}

fn count_sql_steps(_stmt: &rusqlite::Statement) {
    #[cfg(test)]
    MATCH_STEPS.with(|steps| {
        steps.set(steps.get() + _stmt.get_status(rusqlite::StatementStatus::VmStep) as usize)
    });
}

pub(crate) struct Listed {
    found: Catalog,
    positions: HashMap<String, usize>,
    charged: u64,
    systems: Mutex<Option<Arc<Systems>>>,
}

type Failure = (ffi::Error, Option<String>);

#[derive(Default)]
struct Systems {
    texts: HashMap<i64, Result<String, Failure>>,
    failed: Option<Failure>,
    charged: u64,
}

impl Listed {
    fn position(&self, selector: Option<&SheetSelector>) -> Result<usize, IqlebError> {
        if let Some(SheetSelector::Name(name)) = selector {
            if let Some(position) = self.positions.get(name) {
                return Ok(*position);
            }
        }
        let names: Vec<String> = self
            .found
            .features
            .iter()
            .map(|feature| {
                count_match_step();
                feature.table.clone()
            })
            .collect();
        let chosen = resolve_table(&names, selector)?;
        Ok(self.positions[&chosen])
    }

    fn systems(
        &self,
        path: &Path,
        budget: &Budget,
        cancellation: &ConversionCancellation,
    ) -> Result<Arc<Systems>, IqlebError> {
        let mut cached = self.systems.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(systems) = &*cached {
            budget.keep(NAME_STAGE, systems.charged)?;
            return Ok(Arc::clone(systems));
        }
        let ids: Vec<String> = self
            .found
            .features
            .iter()
            .map(|feature| feature.srs_id.to_string())
            .collect();
        let before = budget.used();
        let mut names = Names::new(budget.clone());
        let mut systems = Systems::default();
        with_metadata(path, cancellation, |conn| {
            systems.failed = load_systems(conn, &ids.join(","), &mut names, &mut systems.texts)
                .err()
                .map(failure);
            Ok(())
        })?;
        cancellation.checkpoint(path, cancel::PLANNING)?;
        if let Some(error) = names.refused {
            return Err(error);
        }
        systems.charged = budget.used().saturating_sub(before);
        let systems = Arc::new(systems);
        *cached = Some(Arc::clone(&systems));
        Ok(systems)
    }
}

struct Names {
    budget: Budget,
    refused: Option<IqlebError>,
}

impl Names {
    fn new(budget: Budget) -> Self {
        Self {
            budget,
            refused: None,
        }
    }

    fn charge(&mut self, bytes: usize) -> rusqlite::Result<()> {
        let bytes = (bytes as u64).saturating_mul(NAME_COPIES);
        self.budget.keep(NAME_STAGE, bytes).map_err(|error| {
            self.refused = Some(error);
            rusqlite::Error::InvalidQuery
        })
    }

    fn read(&mut self, row: &Row, index: usize) -> rusqlite::Result<String> {
        if let ValueRef::Text(text) = row.get_ref(index)? {
            self.charge(text.len())?;
        }
        row.get(index)
    }
}

fn catalog(conn: &Connection, names: &mut Names) -> rusqlite::Result<Catalog> {
    let mut found = Catalog::default();
    let mut tables = HashMap::new();
    let mut shadows = sqlite::ShadowTables::default();
    let mut stmt = conn.prepare("SELECT name, type, sql FROM sqlite_master LIMIT ?1")?;
    let mut rows = stmt.query([MAX_OBJECTS as i64 + 1])?;
    let mut seen = 0usize;
    while let Some(row) = rows.next()? {
        seen += 1;
        if seen > MAX_OBJECTS {
            break;
        }
        let mut name = names.read(row, 0)?;
        let kind: String = row.get(1)?;
        let sql: Option<String> = row.get(2)?;
        name.make_ascii_lowercase();
        if kind == "table" {
            if sql
                .as_deref()
                .is_some_and(|sql| sql.to_ascii_lowercase().contains("using rtree"))
            {
                found.rtree_indexes += 1;
            }
            let reserved = name.starts_with("gpkg_") || name.starts_with("gpkgext_");
            if reserved && !CORE_TABLES.contains(&name.as_str()) {
                found.extension_tables += 1;
            }
            let unlisted = if let Some(module) = sql.as_deref().and_then(sqlite::module_of) {
                shadows.register(&name, &module);
                if CORE_TABLES.contains(&name.as_str()) {
                    continue;
                }
                false
            } else {
                !reserved && !name.starts_with("sqlite_")
            };
            tables.insert(name, unlisted);
        }
    }
    found.is_geopackage = tables.contains_key("gpkg_contents");
    found.has_reference_systems = tables.contains_key("gpkg_spatial_ref_sys");
    if !found.is_geopackage {
        return Ok(found);
    }
    let mut geometries = HashMap::new();
    if tables.contains_key("gpkg_geometry_columns") {
        let mut stmt = conn.prepare(
            "SELECT table_name, column_name, srs_id FROM gpkg_geometry_columns LIMIT ?1",
        )?;
        let mut rows = stmt.query([MAX_OBJECTS as i64 + 1])?;
        let mut seen = 0usize;
        while let Some(row) = rows.next()? {
            seen += 1;
            if seen > MAX_OBJECTS {
                found.overfull = Some("gpkg_geometry_columns");
                return Ok(found);
            }
            let mut table = names.read(row, 0)?;
            table.make_ascii_lowercase();
            let column = names.read(row, 1)?;
            let srs_id: i64 = row.get(2)?;
            count_match_step();
            geometries.entry(table).or_insert((column, srs_id));
        }
    }
    let mut stmt = conn.prepare("SELECT table_name, data_type FROM gpkg_contents LIMIT ?1")?;
    let mut rows = stmt.query([MAX_OBJECTS as i64 + 1])?;
    let mut seen = 0usize;
    while let Some(row) = rows.next()? {
        seen += 1;
        if seen > MAX_OBJECTS {
            found.overfull = Some("gpkg_contents");
            return Ok(found);
        }
        let table = names.read(row, 0)?;
        let data_type: String = row.get(1)?;
        let key = table.to_ascii_lowercase();
        if let Some(unlisted) = tables.get_mut(&key) {
            *unlisted = false;
        }
        match data_type.to_ascii_lowercase().as_str() {
            "features" => {
                count_match_step();
                match geometries.get(&key) {
                    Some((column, srs_id)) if tables.contains_key(&key) => {
                        names.charge(column.len())?;
                        found.features.push(Feature {
                            table,
                            column: column.clone(),
                            srs_id: *srs_id,
                        })
                    }
                    _ => found.unreadable_features += 1,
                }
            }
            "tiles" | "2d-gridded-coverage" => found.tiles += 1,
            "attributes" => found.attributes += 1,
            _ => found.other_contents += 1,
        }
    }
    found.unlisted = tables
        .into_iter()
        .filter(|(name, unlisted)| *unlisted && !shadows.contains(name))
        .count() as u64;
    Ok(found)
}

fn read_catalog(
    path: &Path,
    budget: &Budget,
    cancellation: &ConversionCancellation,
) -> Result<Arc<Listed>, IqlebError> {
    let mut read_here = false;
    let listed = shared_catalog(path, || {
        read_here = true;
        load_catalog(path, budget, cancellation)
    })?;
    if !read_here {
        budget.keep(NAME_STAGE, listed.charged)?;
    }
    Ok(listed)
}

fn load_catalog(
    path: &Path,
    budget: &Budget,
    cancellation: &ConversionCancellation,
) -> Result<Listed, IqlebError> {
    let before = budget.used();
    let mut names = Names::new(budget.clone());
    let found = with_metadata(path, cancellation, |conn| catalog(conn, &mut names));
    if let Some(error) = names.refused {
        return Err(error);
    }
    let found = found?;
    if !found.is_geopackage {
        return Err(refuse(
            path,
            "it is an SQLite database with no gpkg_contents table",
        ));
    }
    if let Some(table) = found.overfull {
        return Err(refuse(
            path,
            format!(
                "its {table} table lists more than 60,000 entries, and Iqleb reads at most 60,000"
            ),
        ));
    }
    if found.features.is_empty() {
        let mut held = Vec::new();
        for (count, what) in [
            (found.tiles, "raster tile tables"),
            (found.attributes, "attribute tables"),
            (
                found.unreadable_features,
                "feature tables without a readable geometry column",
            ),
            (found.other_contents, "other content tables"),
            (found.unlisted, "unlisted tables"),
        ] {
            if count > 0 {
                held.push(format!("{count} {what}"));
            }
        }
        let held = if held.is_empty() {
            "no content tables".to_owned()
        } else {
            held.join(", ")
        };
        return Err(refuse(
            path,
            format!("it holds no feature tables, only {held}"),
        ));
    }
    let mut positions = HashMap::new();
    for (position, feature) in found.features.iter().enumerate() {
        positions.entry(feature.table.clone()).or_insert(position);
    }
    Ok(Listed {
        found,
        positions,
        charged: budget.used().saturating_sub(before),
        systems: Mutex::default(),
    })
}

pub(crate) fn table_names(path: &Path) -> Result<Vec<Sheet>, IqlebError> {
    Ok(read_catalog(
        path,
        &Budget::for_conversion(path),
        &ConversionCancellation::new(),
    )?
    .found
    .features
    .iter()
    .map(|feature| Sheet {
        name: feature.table.clone(),
        kind: SheetKind::Worksheet,
        hidden: false,
    })
    .collect())
}

fn choose(
    path: &Path,
    selector: Option<&SheetSelector>,
    budget: &Budget,
    cancellation: &ConversionCancellation,
) -> Result<(Feature, Arc<Listed>), IqlebError> {
    let listed = read_catalog(path, budget, cancellation)?;
    let feature = listed.found.features[listed.position(selector)?].clone();
    Ok((feature, listed))
}

pub(crate) fn resolve(path: &Path, selector: Option<&SheetSelector>) -> Result<String, IqlebError> {
    choose(
        path,
        selector,
        &Budget::for_conversion(path),
        &ConversionCancellation::new(),
    )
    .map(|(feature, _)| feature.table)
}

fn failure(error: rusqlite::Error) -> Failure {
    match error {
        rusqlite::Error::SqliteFailure(code, message) => (code, message),
        other => (ffi::Error::new(ffi::SQLITE_ERROR), Some(other.to_string())),
    }
}

fn system_id(value: ValueRef) -> Option<i64> {
    match value {
        ValueRef::Integer(id) => Some(id),
        ValueRef::Real(id) if id.fract() == 0.0 => Some(id as i64),
        ValueRef::Text(text) => std::str::from_utf8(text).ok()?.parse().ok(),
        _ => None,
    }
}

fn system_text(row: &Row) -> rusqlite::Result<String> {
    let organization = row.get::<_, Option<String>>(0)?;
    let code = row.get::<_, Option<i64>>(1)?;
    let definition = row.get::<_, Option<String>>(2)?;
    let name = row.get::<_, Option<String>>(3)?;
    let definition = definition.filter(|text| {
        let text = text.trim();
        !text.is_empty() && !text.eq_ignore_ascii_case("undefined")
    });
    Ok(match (organization, code) {
        (Some(org), Some(code)) if !org.trim().is_empty() && !org.eq_ignore_ascii_case("none") => {
            format!("{}:{code}", org.trim().to_ascii_uppercase())
        }
        _ => definition
            .or(name)
            .unwrap_or_else(|| "undefined".to_owned()),
    })
}

fn load_systems(
    conn: &Connection,
    ids: &str,
    names: &mut Names,
    texts: &mut HashMap<i64, Result<String, Failure>>,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(&format!(
        "SELECT organization, organization_coordsys_id, definition, srs_name, srs_id \
         FROM gpkg_spatial_ref_sys WHERE srs_id IN ({ids})"
    ))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let Some(id) = system_id(row.get_ref(4)?) else {
            continue;
        };
        if texts.contains_key(&id) {
            continue;
        }
        let text = system_text(row).map_err(failure);
        if let Ok(text) = &text {
            names.charge(text.len())?;
        }
        texts.insert(id, text);
    }
    drop(rows);
    count_sql_steps(&stmt);
    Ok(())
}

fn crs_text(
    path: &Path,
    listed: &Listed,
    srs_id: i64,
    budget: &Budget,
    cancellation: &ConversionCancellation,
) -> Result<String, IqlebError> {
    if srs_id == 0 || srs_id == -1 {
        return Ok("undefined".to_owned());
    }
    if !listed.found.has_reference_systems {
        return Err(refuse(path, "it has no gpkg_spatial_ref_sys table"));
    }
    let systems = listed.systems(path, budget, cancellation)?;
    let failed = |(code, message): &Failure| {
        sqlite::read_error(path, rusqlite::Error::SqliteFailure(*code, message.clone()))
    };
    match (systems.texts.get(&srs_id), &systems.failed) {
        (Some(Ok(text)), _) => Ok(text.clone()),
        (Some(Err(error)), _) | (None, Some(error)) => Err(failed(error)),
        (None, None) => Err(refuse(
            path,
            format!("its geometry column declares the spatial reference system {srs_id}, which gpkg_spatial_ref_sys does not hold"),
        )),
    }
}

enum Rejected {
    Row(u64, String),
    Refused(IqlebError),
}

fn survey(
    path: &Path,
    feature: &Feature,
    budget: &Budget,
    cancellation: &ConversionCancellation,
) -> Result<Report, IqlebError> {
    let sql = format!(
        "SELECT {} FROM {}",
        quote(&feature.column),
        quote(&feature.table)
    );
    let outcome = with_metadata(path, cancellation, |conn| {
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        let mut report = Report::default();
        let mut vertices = Vertices::default();
        let mut row_number = 0u64;
        while let Some(row) = rows.next()? {
            if row_number.is_multiple_of(SCAN_CHECK_INTERVAL) {
                if let Err(error) = cancellation.checkpoint(path, cancel::DECODE) {
                    return Ok(Err(Rejected::Refused(error)));
                }
            }
            row_number += 1;
            report.features += 1;
            match row.get_ref(0)? {
                ValueRef::Null => report.null_geometries += 1,
                ValueRef::Blob(bytes) => {
                    let _working = match budget.reserve(
                        "a GeoPackage geometry",
                        (bytes.len() as u64).saturating_mul(EXPANSION),
                    ) {
                        Ok(charge) => charge,
                        Err(error) => return Ok(Err(Rejected::Refused(error))),
                    };
                    match blob::decode(bytes, &mut vertices) {
                        Ok(decoded) if decoded.geometry.is_some() => {
                            report.note_dropped(decoded.dropped)
                        }
                        Ok(_) => report.null_geometries += 1,
                        Err(detail) => return Ok(Err(Rejected::Row(row_number, detail))),
                    }
                }
                _ => {
                    return Ok(Err(Rejected::Row(
                        row_number,
                        "the geometry column holds a value that is not a blob".to_owned(),
                    )))
                }
            }
        }
        report.vertices = vertices.count;
        Ok(Ok(report))
    })?;
    outcome.map_err(|failure| match failure {
        Rejected::Row(number, detail) => refuse(
            path,
            format!("table '{}', row {number}: {detail}", feature.table),
        ),
        Rejected::Refused(error) => error,
    })
}

fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

struct Batches {
    inner: Box<dyn Iterator<Item = Result<RecordBatch, IqlebError>> + Send>,
    schema: SchemaRef,
    column: usize,
    table: String,
    path: std::path::PathBuf,
    budget: Budget,
    vertices: Vertices,
    rows: u64,
    failed: bool,
}

impl Batches {
    fn convert(&mut self, batch: RecordBatch) -> Result<RecordBatch, IqlebError> {
        let source = batch.column(self.column).clone();
        let blobs = source.as_any().downcast_ref::<BinaryArray>();
        let mut geometry = StringBuilder::new();
        let mut charges: Vec<Charge> = Vec::new();
        for row in 0..source.len() {
            self.rows += 1;
            if source.is_null(row) {
                geometry.append_null();
                continue;
            }
            let fail = |detail: String| {
                refuse(
                    &self.path,
                    format!("table '{}', row {}: {detail}", self.table, self.rows),
                )
            };
            let Some(bytes) = blobs.map(|blobs| blobs.value(row)) else {
                return Err(fail(
                    "the geometry column holds a value that is not a blob".to_owned(),
                ));
            };
            let _working = self.budget.reserve(
                "a GeoPackage geometry",
                (bytes.len() as u64).saturating_mul(EXPANSION),
            )?;
            match blob::decode(bytes, &mut self.vertices)
                .map_err(fail)?
                .geometry
            {
                Some(shape) => {
                    let text = shape.to_wkt();
                    charges.push(charged_repeat(
                        &self.budget,
                        TEXT_STAGE,
                        1,
                        text.len() as u64,
                    )?);
                    geometry.append_value(text);
                }
                None => geometry.append_null(),
            }
        }
        let mut columns: Vec<ArrayRef> = vec![Arc::new(geometry.finish())];
        for (index, column) in batch.columns().iter().enumerate() {
            if index != self.column {
                columns.push(column.clone());
            }
        }
        RecordBatch::try_new(self.schema.clone(), columns)
            .map_err(|e| IqlebError::read(&self.path, e))
    }
}

impl Iterator for Batches {
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.failed {
            return None;
        }
        let batch = match self.inner.next()? {
            Ok(batch) => batch,
            Err(error) => {
                self.failed = true;
                return Some(Err(error));
            }
        };
        let built = self.convert(batch);
        self.failed = built.is_err();
        Some(built)
    }
}

pub(crate) fn open(
    path: &Path,
    selector: Option<&SheetSelector>,
    cancellation: &ConversionCancellation,
) -> Result<BatchSource, IqlebError> {
    let budget = Budget::for_conversion(path);
    let (feature, listed) = choose(path, selector, &budget, cancellation)?;
    let others = &listed.found;
    let crs = crs_text(path, &listed, feature.srs_id, &budget, cancellation)?;
    let mut report = survey(path, &feature, &budget, cancellation)?;
    report.count_ignored("R-tree indexes", others.rtree_indexes);
    report.count_ignored("extension tables", others.extension_tables);
    report.count_dropped_by("raster tile tables", others.tiles);
    report.count_dropped_by("attribute tables", others.attributes);
    report.count_dropped_by("other content tables", others.other_contents);
    report.count_dropped_by("unlisted tables", others.unlisted);
    report.count_dropped_by(
        "feature tables without a readable geometry column",
        others.unreadable_features,
    );
    let source = sqlite::open(
        path,
        Some(&SheetSelector::Name(feature.table.clone())),
        false,
        cancellation,
    )?;
    let column = source
        .schema
        .fields()
        .iter()
        .position(|field| field.name().eq_ignore_ascii_case(&feature.column))
        .ok_or_else(|| {
            refuse(
                path,
                format!(
                    "table '{}' has no column '{}', the geometry column gpkg_geometry_columns names",
                    feature.table, feature.column
                ),
            )
        })?;
    if source
        .schema
        .fields()
        .iter()
        .enumerate()
        .any(|(index, field)| index != column && field.name() == GEOMETRY_COLUMN)
    {
        return Err(refuse(
            path,
            format!(
                "an attribute is already named '{GEOMETRY_COLUMN}', the name of the geometry column"
            ),
        ));
    }
    let schema = geometry_schema(
        &crs,
        source
            .schema
            .fields()
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != column)
            .map(|(_, field)| field.as_ref().clone()),
    );
    let left_out = selector.map_or_else(
        || {
            others
                .features
                .iter()
                .filter(|other| other.table != feature.table)
                .count()
        },
        |_| 0,
    );
    let note = Note::combine(
        report_notes("GeoPackage", &crs, &report)
            .into_iter()
            .chain(source.note)
            .chain(Note::sheet_chosen(&feature.table, left_out, "table"))
            .collect(),
    );
    Ok(BatchSource {
        schema: schema.clone(),
        total_rows: source.total_rows,
        bytes_read: source.bytes_read,
        batches: Box::new(Batches {
            inner: source.batches,
            schema,
            column,
            table: feature.table,
            path: path.to_path_buf(),
            budget,
            vertices: Vertices::default(),
            rows: 0,
            failed: false,
        }),
        note,
        metadata_stats: None,
    })
}

#[cfg(test)]
mod tests;
