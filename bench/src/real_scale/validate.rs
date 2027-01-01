use std::collections::BTreeSet;
use std::error::Error;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;

use arrow::array::Array;
use arrow::csv::reader::Format;
use arrow::datatypes::{DataType, Field, Schema};
use arrow::error::ArrowError;
use arrow::ipc::reader::FileReader;
use arrow::json::reader::infer_json_schema;
use arrow::record_batch::RecordBatch;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};

use super::{rows, sqlite as database};

const NULLABLE: [&str; 1] = ["note"];
const DATABASE_NULLABLE: [&str; 3] = ["amount", "note", "payload"];

fn fits(kind: &str, found: &DataType) -> bool {
    let text = matches!(
        found,
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View
    );
    match kind {
        "int64" | "float64" => found.is_numeric(),
        "bool" => found == &DataType::Boolean,
        "utf8" => text,
        "date32" | "timestamp_us" => text || found.is_temporal(),
        _ => true,
    }
}

fn stored_as(kind: &str, found: ValueRef) -> bool {
    match kind {
        "int64" | "float64" => matches!(found, ValueRef::Integer(_) | ValueRef::Real(_)),
        "utf8" => matches!(found, ValueRef::Text(_)),
        "blob" => matches!(found, ValueRef::Blob(_)),
        _ => true,
    }
}

type Known = (
    &'static [(&'static str, &'static str)],
    &'static [&'static str],
);

pub struct Expected {
    pub rows: u64,
    pub columns: u64,
    pub tables: Option<u64>,
}

impl Expected {
    fn columns_match(&self, found: usize) -> Result<(), String> {
        if found as u64 == self.columns {
            return Ok(());
        }
        Err(format!("{found} columns instead of {}", self.columns))
    }

    fn rows_match(&self, found: u64) -> Result<(), String> {
        if found == self.rows {
            return Ok(());
        }
        Err(format!("{found} rows instead of {}", self.rows))
    }

    fn known(&self) -> Known {
        if self.columns == database::COLUMNS {
            (&database::SCHEMA, &DATABASE_NULLABLE)
        } else {
            (&rows::SCHEMA, &NULLABLE)
        }
    }

    fn decoded(
        &self,
        schema: &Schema,
        typed: bool,
        batches: impl Iterator<Item = Result<RecordBatch, ArrowError>>,
    ) -> Result<(), Box<dyn Error>> {
        self.columns_match(schema.fields().len())?;
        let (known, nullable) = self.known();
        let mut filled = Vec::new();
        for (name, kind) in known {
            let column = schema.index_of(name)?;
            let found = schema.field(column).data_type();
            if typed && !fits(kind, found) {
                return Err(format!("column {name} is {found} instead of {kind}").into());
            }
            if !nullable.contains(name) {
                filled.push((name, column));
            }
        }
        let mut rows = 0;
        for batch in batches {
            let batch = batch?;
            rows += batch.num_rows() as u64;
            for (name, column) in &filled {
                let empty = batch.column(*column).logical_null_count();
                if empty > 0 {
                    return Err(format!("column {name} lost {empty} values").into());
                }
            }
        }
        Ok(self.rows_match(rows)?)
    }
}

fn parquet(path: &Path, expected: &Expected) -> Result<String, Box<dyn Error>> {
    let builder = ParquetRecordBatchReaderBuilder::try_new(File::open(path)?)?;
    let codecs: BTreeSet<String> = builder
        .metadata()
        .row_groups()
        .iter()
        .flat_map(|group| group.columns())
        .map(|column| {
            let codec = column.compression().to_string();
            codec.split('(').next().unwrap_or_default().to_owned()
        })
        .collect();
    let schema = builder.schema().clone();
    expected.decoded(&schema, true, builder.build()?)?;
    let codecs: Vec<String> = codecs.into_iter().collect();
    Ok(format!(", codec={}", codecs.join("+")))
}

fn arrow_file(path: &Path, expected: &Expected) -> Result<String, Box<dyn Error>> {
    let reader = FileReader::try_new(File::open(path)?, None)?;
    expected.decoded(&reader.schema(), true, reader)?;
    Ok(String::new())
}

fn delimited(path: &Path, separator: u8, expected: &Expected) -> Result<String, Box<dyn Error>> {
    let mut file = File::open(path)?;
    let mut last = [0];
    file.seek(SeekFrom::End(-1))?;
    file.read_exact(&mut last)?;
    if last != *b"\n" {
        return Err("the last line has no line break".into());
    }
    file.rewind()?;
    let format = Format::default()
        .with_header(true)
        .with_delimiter(separator);
    let (header, _) = format.infer_schema(&mut file, Some(0))?;
    file.rewind()?;
    let text: Vec<Field> = header
        .fields()
        .iter()
        .map(|field| Field::new(field.name(), DataType::Utf8, true))
        .collect();
    let schema = Arc::new(Schema::new(text));
    let reader = arrow::csv::ReaderBuilder::new(schema.clone())
        .with_format(format)
        .build(file)?;
    expected.decoded(&schema, false, reader)?;
    Ok(String::new())
}

fn jsonl(path: &Path, expected: &Expected) -> Result<String, Box<dyn Error>> {
    let mut reader = BufReader::new(File::open(path)?);
    let (schema, _) = infer_json_schema(&mut reader, None)?;
    reader.rewind()?;
    let schema = Arc::new(schema);
    let reader = arrow::json::ReaderBuilder::new(schema.clone()).build(reader)?;
    expected.decoded(&schema, true, reader)?;
    Ok(String::new())
}

fn sqlite(path: &Path, expected: &Expected) -> Result<String, Box<dyn Error>> {
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut listed =
        connection.prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")?;
    let tables: Vec<String> = listed
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    let wanted = expected.tables.unwrap_or(1);
    if tables.len() as u64 != wanted {
        return Err(format!("{} tables instead of {wanted}", tables.len()).into());
    }
    if expected.tables.is_some() && tables != database::TABLES {
        return Err(format!("the tables are {}", tables.join(", ")).into());
    }
    let (known, nullable) = expected.known();
    let mut rows = 0;
    for table in &tables {
        let quoted = table.replace('"', "\"\"");
        let mut query = connection.prepare(&format!("SELECT * FROM \"{quoted}\""))?;
        expected.columns_match(query.column_count())?;
        let columns = known
            .iter()
            .map(|(name, kind)| Ok((*name, *kind, query.column_index(name)?)))
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut cursor = query.query([])?;
        while let Some(row) = cursor.next()? {
            rows += 1;
            for (name, kind, at) in &columns {
                match row.get_ref(*at)? {
                    ValueRef::Null if nullable.contains(name) => {}
                    ValueRef::Null => {
                        return Err(format!("{table}: column {name} lost a value").into())
                    }
                    value if stored_as(kind, value) => {}
                    value => {
                        let found = value.data_type();
                        return Err(format!("{table}: {name} is {found} instead of {kind}").into());
                    }
                }
            }
        }
    }
    expected.rows_match(rows)?;
    Ok(format!(", {wanted} tables"))
}

pub fn validate(format: &str, path: &Path, expected: &Expected) -> Result<String, String> {
    let checked = match format {
        "parquet" => parquet(path, expected),
        "arrow" => arrow_file(path, expected),
        "csv" => delimited(path, b',', expected),
        "tsv" => delimited(path, b'\t', expected),
        "jsonl" => jsonl(path, expected),
        "sqlite" => sqlite(path, expected),
        _ => Err(format!("no validator reads '{format}'").into()),
    };
    match checked {
        Ok(extra) => Ok(format!(
            "{format} verified: {} rows, {} columns{extra}",
            expected.rows, expected.columns
        )),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}
