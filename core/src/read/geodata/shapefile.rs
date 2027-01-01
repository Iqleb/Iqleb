use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arrow::array::{ArrayRef, RecordBatch, StringBuilder};
use arrow::datatypes::SchemaRef;

mod records;
mod rings;
mod sidecars;

use self::records::{check_file_type, index_records, read_header, Shapes};
use super::model::Vertices;
use super::{geometry_schema, report_notes, Report, GEOMETRY_COLUMN};
use crate::cancel::{self, ConversionCancellation};
use crate::format::CsvOptions;
use crate::note::Note;
use crate::read::dbf;
use crate::read::guard::{charged_repeat, Budget, Charge};
use crate::read::BatchSource;
use crate::{Detail, IqlebError};

const FLAG_CHECK_INTERVAL: u64 = 4_096;
const TEXT_STAGE: &str = "Shapefile geometry text";

fn refuse(path: &Path, detail: impl ToString) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("an Esri Shapefile"),
        detail: Detail::read_refused(detail),
    }
}

struct Flags {
    reader: BufReader<File>,
    path: PathBuf,
    skip: i64,
}

impl Flags {
    fn open(path: &Path, layout: &dbf::Layout) -> Result<Self, IqlebError> {
        let mut file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
        file.seek(SeekFrom::Start(layout.header_len))
            .map_err(|e| IqlebError::io(path, e))?;
        Ok(Self {
            reader: BufReader::with_capacity(1 << 20, file),
            path: path.to_path_buf(),
            skip: i64::try_from(layout.record_len - 1).unwrap_or(i64::MAX),
        })
    }

    fn alive(&mut self) -> Result<bool, IqlebError> {
        let mut flag = [0u8; 1];
        self.reader
            .read_exact(&mut flag)
            .map_err(|e| IqlebError::io(&self.path, e))?;
        self.reader
            .seek_relative(self.skip)
            .map_err(|e| IqlebError::io(&self.path, e))?;
        Ok(flag[0] != dbf::DELETED)
    }
}

struct Sources {
    shapes: Shapes,
    flags: Flags,
}

impl Sources {
    fn open(
        shp: &Path,
        shx: &Path,
        dbf_path: &Path,
        layout: &dbf::Layout,
        file_type: i32,
        budget: &Budget,
    ) -> Result<Self, IqlebError> {
        Ok(Self {
            shapes: Shapes::open(shp, shx, file_type, budget)?,
            flags: Flags::open(dbf_path, layout)?,
        })
    }
}

fn survey(
    mut sources: Sources,
    records: u64,
    path: &Path,
    cancellation: &ConversionCancellation,
) -> Result<Report, IqlebError> {
    let mut report = Report::default();
    let mut vertices = Vertices::default();
    for number in 0..records {
        if number.is_multiple_of(FLAG_CHECK_INTERVAL) {
            cancellation.checkpoint(path, cancel::DECODE)?;
        }
        if !sources.flags.alive()? {
            sources.shapes.skip()?;
            continue;
        }
        let decoded = sources.shapes.next(&mut vertices)?;
        report.features += 1;
        report.orphan_rings += decoded.orphan_rings;
        match decoded.geometry {
            Some(_) => report.note_dropped(decoded.dropped),
            None => report.null_geometries += 1,
        }
    }
    report.vertices = vertices.count;
    Ok(report)
}

struct Batches {
    attributes: Box<dyn Iterator<Item = Result<RecordBatch, IqlebError>> + Send>,
    sources: Sources,
    schema: SchemaRef,
    vertices: Vertices,
    budget: Budget,
    path: PathBuf,
    cancellation: ConversionCancellation,
    failed: bool,
}

impl Batches {
    fn build(&mut self, attributes: RecordBatch) -> Result<RecordBatch, IqlebError> {
        self.cancellation.checkpoint(&self.path, cancel::DECODE)?;
        let mut geometry = StringBuilder::new();
        let mut charges: Vec<Charge> = Vec::new();
        for _ in 0..attributes.num_rows() {
            while !self.sources.flags.alive()? {
                self.sources.shapes.skip()?;
            }
            let decoded = self.sources.shapes.next(&mut self.vertices)?;
            match decoded.geometry {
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
        columns.extend(attributes.columns().iter().cloned());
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
        let attributes = match self.attributes.next()? {
            Ok(batch) => batch,
            Err(error) => {
                self.failed = true;
                return Some(Err(error));
            }
        };
        let built = self.build(attributes);
        self.failed = built.is_err();
        Some(built)
    }
}

pub(crate) fn open(
    path: &Path,
    csv: &CsvOptions,
    cancellation: &ConversionCancellation,
) -> Result<BatchSource, IqlebError> {
    let budget = Budget::for_conversion(path);
    let siblings = sidecars::find(path)?;
    let mut shp = File::open(path).map_err(|e| IqlebError::io(path, e))?;
    let file_type = read_header(&mut shp, path, ".shp file")?;
    check_file_type(path, file_type)?;
    let mut shx = File::open(&siblings.shx).map_err(|e| IqlebError::io(&siblings.shx, e))?;
    let index_type = read_header(&mut shx, &siblings.shx, ".shx file")?;
    if index_type != file_type {
        return Err(refuse(
            &siblings.shx,
            format!("its shape type {index_type} differs from the .shp file's {file_type}"),
        ));
    }
    let shx_len = shx
        .metadata()
        .map_err(|e| IqlebError::io(&siblings.shx, e))?
        .len();
    let indexed = index_records(&siblings.shx, shx_len)?;
    let layout = dbf::layout(&siblings.dbf, &budget)?;
    if layout.records != indexed {
        return Err(refuse(
            path,
            format!(
                "its index lists {indexed} records and its attribute table {}",
                layout.records
            ),
        ));
    }
    let crs = sidecars::crs(siblings.prj.as_deref(), &budget)?;
    let encoding = match csv.encoding {
        Some(encoding) => Some(encoding),
        None => sidecars::encoding(siblings.cpg.as_deref(), &budget)?,
    };
    let table_options = CsvOptions {
        encoding,
        ..csv.clone()
    };
    let attributes = dbf::open(&siblings.dbf, &table_options)?;
    if attributes
        .schema
        .fields()
        .iter()
        .any(|field| field.name() == GEOMETRY_COLUMN)
    {
        return Err(refuse(
            &siblings.dbf,
            format!(
                "an attribute is already named '{GEOMETRY_COLUMN}', the name of the geometry column"
            ),
        ));
    }
    let sources = || {
        Sources::open(
            path,
            &siblings.shx,
            &siblings.dbf,
            &layout,
            file_type,
            &budget,
        )
    };
    let report = survey(sources()?, layout.records, path, cancellation)?;
    let schema = geometry_schema(
        &crs,
        attributes
            .schema
            .fields()
            .iter()
            .map(|field| field.as_ref().clone()),
    );
    let mut notes = report_notes("Shapefile", &crs, &report);
    notes.extend(attributes.note);
    let sources = sources()?;
    Ok(BatchSource {
        schema: schema.clone(),
        total_rows: attributes.total_rows,
        bytes_read: attributes.bytes_read,
        batches: Box::new(Batches {
            attributes: attributes.batches,
            sources,
            schema,
            vertices: Vertices::default(),
            budget,
            path: path.to_path_buf(),
            cancellation: cancellation.clone(),
            failed: false,
        }),
        note: Note::combine(notes),
        metadata_stats: None,
    })
}
