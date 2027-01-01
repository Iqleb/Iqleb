use arrow::array::RecordBatch;
use arrow::datatypes::{Field, Schema, SchemaRef};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[cfg(test)]
mod batch_tests;
mod cells;
mod errors;
#[cfg(test)]
mod family_tests;
mod header;
mod memo;
#[cfg(test)]
mod memo_tests;
pub(super) mod pages;

use self::cells::{Cell, Column, Kind, MAX_EXACT_INTEGER_DIGITS};
use self::errors::{refuse, truncated};
use self::header::{field_name, Header, RawField};
use self::memo::{Memo, MAX_MEMO_BYTES};
use super::guard::{charged_read_exact, charged_repeat, Budget, Charge};
use super::{BatchSource, BATCH_SIZE};
use crate::format::CsvOptions;
use crate::note::{Note, NoteDetail, NoteKind};
use crate::types::check_duplicate_columns;
use crate::{InputEncoding, IqlebError};

const BATCH_RAW_BYTES: usize = 16 * 1024 * 1024;
const BATCH_STAGE: &str = "a dBase record batch";
const CELL_BYTES: usize = 16;
const TEXT_EXPANSION: usize = 3;
pub(super) const DELETED: u8 = 0x2A;
const LIVE: u8 = 0x20;

struct FieldPlan {
    name: String,
    kind: Kind,
    offset: usize,
    length: usize,
    null_bit: Option<usize>,
}

struct Held {
    memo_bytes: u64,
    charge: Charge,
}

struct Plan {
    fields: Vec<FieldPlan>,
    null_flags_at: Option<usize>,
    needs_memo: bool,
}

fn type_name(kind: u8) -> String {
    match kind {
        b'G' => "G (general/OLE)".to_owned(),
        b'P' => "P (picture)".to_owned(),
        b'V' | b'Q' => format!("{} (variable-length)", char::from(kind)),
        other if other.is_ascii_graphic() => char::from(other).to_string(),
        other => format!("0x{other:02X}"),
    }
}

fn plan(path: &Path, header: &Header, encoding: InputEncoding) -> Result<Plan, IqlebError> {
    let mut fields = Vec::new();
    let mut null_flags_at = None;
    let mut next_null_bit = 0usize;
    let mut needs_memo = false;
    for (index, raw) in header.fields.iter().enumerate() {
        let name = field_name(path, encoding, &raw.name, index)?;
        if header.is_foxpro() && (raw.kind == b'0' || raw.flags & 0x01 != 0) {
            if raw.kind == b'0' && name.eq_ignore_ascii_case("_NullFlags") {
                null_flags_at = Some(raw.offset);
            }
            continue;
        }
        let kind = field_kind(path, header, raw, &name)?;
        needs_memo |= matches!(kind, Kind::Memo | Kind::MemoBytes);
        let null_bit = (header.is_foxpro() && raw.flags & 0x02 != 0).then(|| {
            next_null_bit += 1;
            next_null_bit - 1
        });
        fields.push(FieldPlan {
            name,
            kind,
            offset: raw.offset,
            length: raw.length,
            null_bit,
        });
    }
    if fields.is_empty() {
        return Err(refuse(path, "it declares no readable fields"));
    }
    check_duplicate_columns(fields.iter().map(|f| f.name.as_str()))?;
    Ok(Plan {
        fields,
        null_flags_at,
        needs_memo,
    })
}

fn field_kind(
    path: &Path,
    header: &Header,
    raw: &RawField,
    name: &str,
) -> Result<Kind, IqlebError> {
    let sized = |kind: Kind, length: usize| {
        if raw.length == length {
            Ok(kind)
        } else {
            Err(refuse(
                path,
                format!(
                    "field '{name}' of type {} is {} bytes wide, not {length}",
                    type_name(raw.kind),
                    raw.length
                ),
            ))
        }
    };
    let binary = header.is_foxpro() && raw.flags & 0x04 != 0;
    match raw.kind {
        b'C' if raw.length >= 1 => Ok(if binary { Kind::Bytes } else { Kind::Text }),
        b'M' if raw.length == 4 || raw.length == 10 => {
            Ok(if binary { Kind::MemoBytes } else { Kind::Memo })
        }
        b'N' if raw.length >= 1 => Ok(
            if raw.decimals == 0 && raw.length <= MAX_EXACT_INTEGER_DIGITS {
                Kind::Integer
            } else {
                Kind::DecimalText
            },
        ),
        b'F' if raw.length >= 1 => Ok(Kind::Float),
        b'L' => sized(Kind::Logical, 1),
        b'D' => sized(Kind::Date, 8),
        b'T' => sized(Kind::DateTime, 8),
        b'I' | b'+' => sized(Kind::Int32, 4),
        b'B' if header.is_foxpro() => sized(Kind::Double, 8),
        b'Y' => sized(Kind::Currency, 8),
        other => Err(refuse(
            path,
            format!(
                "field '{name}' has type {}, which Iqleb does not read",
                type_name(other)
            ),
        )),
    }
}

fn count_deleted(file: &mut File, path: &Path, header: &Header) -> Result<u64, IqlebError> {
    file.seek(SeekFrom::Start(header.header_len))
        .map_err(|e| IqlebError::io(path, e))?;
    let mut reader = BufReader::with_capacity(1 << 20, file);
    let skip = i64::try_from(header.record_len - 1).unwrap_or(i64::MAX);
    let mut deleted = 0u64;
    for record in 0..header.records {
        let mut flag = [0u8; 1];
        reader.read_exact(&mut flag).map_err(|e| match e.kind() {
            std::io::ErrorKind::UnexpectedEof => truncated(path, "it ends inside the records"),
            _ => IqlebError::io(path, e),
        })?;
        match flag[0] {
            LIVE => {}
            DELETED => deleted += 1,
            other => {
                return Err(refuse(
                    path,
                    format!(
                    "record {} starts with 0x{other:02X}, not a live (0x20) or deleted (0x2A) flag",
                    record + 1
                ),
                ))
            }
        }
        reader
            .seek_relative(skip)
            .map_err(|e| IqlebError::io(path, e))?;
    }
    Ok(deleted)
}

pub(crate) fn open(path: &Path, csv: &CsvOptions) -> Result<BatchSource, IqlebError> {
    open_with(path, csv, Budget::for_conversion(path))
}

pub(super) struct Layout {
    pub(super) records: u64,
    pub(super) header_len: u64,
    pub(super) record_len: usize,
}

pub(super) fn layout(path: &Path, budget: &Budget) -> Result<Layout, IqlebError> {
    let mut file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
    let header = header::read(&mut file, path, budget)?;
    Ok(Layout {
        records: header.records,
        header_len: header.header_len,
        record_len: header.record_len,
    })
}

fn open_with(path: &Path, csv: &CsvOptions, budget: Budget) -> Result<BatchSource, IqlebError> {
    let mut file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
    let header = header::read(&mut file, path, &budget)?;
    let encoding = pages::choose(path, header.driver, csv.encoding)?;
    let plan = plan(path, &header, encoding)?;
    let memo = plan
        .needs_memo
        .then(|| memo::open(path, header.memo_flavor(), budget.clone()))
        .transpose()?;
    let deleted = count_deleted(&mut file, path, &header)?;
    file.seek(SeekFrom::Start(header.header_len))
        .map_err(|e| IqlebError::io(path, e))?;
    let schema: SchemaRef = Arc::new(Schema::new(
        plan.fields
            .iter()
            .map(|f| Field::new(&f.name, f.kind.data_type(), true))
            .collect::<Vec<_>>(),
    ));
    let bytes_read = Arc::new(AtomicU64::new(0));
    let note = (deleted > 0).then(|| {
        Note::new(
            format!(
                "Skipped {deleted} record{} flagged as deleted.",
                if deleted == 1 { "" } else { "s" }
            ),
            NoteDetail {
                count: Some(deleted),
                ..NoteDetail::new(NoteKind::DeletedRecordsSkipped)
            },
        )
    });
    let batches = Batches {
        reader: BufReader::new(file),
        path: path.to_path_buf(),
        schema: schema.clone(),
        plan,
        encoding,
        memo,
        remaining: header.records,
        record_len: header.record_len,
        position: 0,
        bytes_read: bytes_read.clone(),
        budget,
        failed: false,
    };
    Ok(BatchSource {
        schema,
        total_rows: Some(header.records - deleted),
        bytes_read: Some(bytes_read),
        batches: Box::new(batches),
        note,
        metadata_stats: None,
    })
}

struct Batches {
    reader: BufReader<File>,
    path: PathBuf,
    schema: SchemaRef,
    plan: Plan,
    encoding: InputEncoding,
    memo: Option<Memo>,
    remaining: u64,
    record_len: usize,
    position: u64,
    bytes_read: Arc<AtomicU64>,
    budget: Budget,
    failed: bool,
}

impl Batches {
    fn text(&self, record: u64, field: &FieldPlan, bytes: &[u8]) -> Result<String, IqlebError> {
        pages::decode(self.encoding, bytes).map_err(|byte| {
            self.bad(
                record,
                field,
                format!("byte 0x{byte:02X} is not defined in {}", self.encoding),
            )
        })
    }

    fn bad(&self, record: u64, field: &FieldPlan, detail: impl std::fmt::Display) -> IqlebError {
        refuse(
            &self.path,
            format!("record {record}, field '{}': {detail}", field.name),
        )
    }

    fn cell(
        &mut self,
        record: u64,
        field_at: usize,
        row: &[u8],
        held: &mut Held,
    ) -> Result<Cell, IqlebError> {
        let field = &self.plan.fields[field_at];
        if let (Some(bit), Some(at)) = (field.null_bit, self.plan.null_flags_at) {
            if row
                .get(at + bit / 8)
                .is_some_and(|byte| byte >> (bit % 8) & 1 == 1)
            {
                return Ok(Cell::Null);
            }
        }
        let bytes = &row[field.offset..field.offset + field.length];
        let parsed = match field.kind {
            Kind::Text => {
                return self
                    .text(record, field, cells::trim_text(bytes))
                    .map(Cell::Text)
            }
            Kind::Bytes => Ok(Cell::Bytes(bytes.to_vec())),
            Kind::Memo | Kind::MemoBytes => return self.memo_cell(record, field_at, bytes, held),
            Kind::Integer => cells::integer(bytes),
            Kind::DecimalText => {
                let parsed = cells::decimal_text(bytes);
                if let Ok(Cell::Text(text)) = &parsed {
                    let longer = text.len().saturating_sub(field.length);
                    held.charge.extend(BATCH_STAGE, longer as u64)?;
                }
                parsed
            }
            Kind::Float => cells::float(bytes),
            Kind::Logical => cells::logical(bytes),
            Kind::Date => cells::date(bytes),
            Kind::DateTime => cells::datetime(bytes),
            Kind::Int32 => Ok(cells::int32(bytes)),
            Kind::Double => Ok(cells::double(bytes)),
            Kind::Currency => Ok(cells::currency(bytes)),
        };
        parsed.map_err(|detail| self.bad(record, field, detail))
    }

    fn memo_cell(
        &mut self,
        record: u64,
        field_at: usize,
        bytes: &[u8],
        held: &mut Held,
    ) -> Result<Cell, IqlebError> {
        let field = &self.plan.fields[field_at];
        let number = if bytes.len() == 4 {
            u64::from(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        } else {
            let digits = cells::trim_text(bytes)
                .iter()
                .copied()
                .filter(|b| *b != b' ')
                .collect::<Vec<_>>();
            if digits.is_empty() {
                0
            } else {
                std::str::from_utf8(&digits)
                    .ok()
                    .and_then(|text| text.parse::<u64>().ok())
                    .ok_or_else(|| {
                        self.bad(record, field, "the memo block number is not a number")
                    })?
            }
        };
        if number == 0 {
            return Ok(Cell::Null);
        }
        let memo = self
            .memo
            .as_mut()
            .expect("a table with memo fields opens its memo file");
        let data = memo.read(number).map_err(|error| match error {
            IqlebError::InvalidData {
                path,
                expected,
                detail,
            } => IqlebError::InvalidData {
                path,
                expected,
                detail: crate::Detail::read_refused(format!(
                    "record {record}, field '{}': {detail}",
                    field.name
                )),
            },
            other => other,
        })?;
        held.memo_bytes += data.len() as u64;
        if field.kind == Kind::MemoBytes {
            held.charge.extend(BATCH_STAGE, data.len() as u64)?;
            return Ok(Cell::Bytes(data.to_vec()));
        }
        let text = self.text(record, field, &data)?;
        drop(data);
        held.charge.extend(BATCH_STAGE, text.len() as u64)?;
        Ok(Cell::Text(text))
    }
}

impl Iterator for Batches {
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.failed || self.remaining == 0 {
            return None;
        }
        let rows_wanted = (BATCH_RAW_BYTES / self.record_len).clamp(1, BATCH_SIZE) as u64;
        let take = rows_wanted.min(self.remaining);
        let batch_bytes = take * self.record_len as u64;
        let raw = match charged_read_exact(&mut self.reader, &self.budget, BATCH_STAGE, batch_bytes)
        {
            Ok(raw) => raw,
            Err(error) => {
                self.failed = true;
                return Some(Err(match error {
                    IqlebError::Io { source, .. }
                        if source.kind() == std::io::ErrorKind::UnexpectedEof =>
                    {
                        truncated(&self.path, "it ends inside the records")
                    }
                    other => other,
                }));
            }
        };
        let cell_bytes =
            (self.plan.fields.len() * CELL_BYTES + self.record_len * TEXT_EXPANSION) as u64;
        let builders = match charged_repeat(&self.budget, BATCH_STAGE, cell_bytes, take) {
            Ok(charge) => charge,
            Err(error) => {
                self.failed = true;
                return Some(Err(error));
            }
        };
        self.bytes_read.fetch_add(batch_bytes, Ordering::Relaxed);
        let mut columns: Vec<Column> = self
            .plan
            .fields
            .iter()
            .map(|f| Column::new(f.kind))
            .collect();
        let mut held = Held {
            memo_bytes: 0,
            charge: builders,
        };
        let mut consumed = 0u64;
        for row in raw.chunks_exact(self.record_len) {
            consumed += 1;
            self.position += 1;
            if row[0] == DELETED {
                continue;
            }
            for (at, column) in columns.iter_mut().enumerate() {
                match self.cell(self.position, at, row, &mut held) {
                    Ok(cell) => column.push(cell),
                    Err(error) => {
                        self.failed = true;
                        return Some(Err(error));
                    }
                }
            }
            if held.memo_bytes > MAX_MEMO_BYTES {
                break;
            }
        }
        if consumed < take {
            let unread = (take - consumed) as i64 * self.record_len as i64;
            if self.reader.seek_relative(-unread).is_err() {
                self.failed = true;
                return Some(Err(refuse(
                    &self.path,
                    "could not resume reading after a large memo",
                )));
            }
        }
        self.remaining -= consumed;
        let arrays = columns.iter_mut().map(Column::finish).collect();
        Some(
            RecordBatch::try_new(self.schema.clone(), arrays).map_err(|error| {
                self.failed = true;
                IqlebError::read(&self.path, error)
            }),
        )
    }
}
