use std::fs::File;
use std::io::{BufRead, BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::Path;

use apache_avro::schema::{
    DecimalSchema, InnerDecimalSchema, NamesRef, NamespaceRef, ResolvedSchema, UuidSchema,
};
use apache_avro::types::Value;
use apache_avro::Schema;

use super::names;
use super::width::{read_bytes, read_long};
use super::MAX_AVRO_ALLOCATION_BYTES;
use crate::read::BATCH_SIZE;

#[cfg(test)]
thread_local! {
    pub(super) static WALK_STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

const MAX_SCANNED_RECORDS: u64 = 1 << 22;
pub(super) const BASE_UNCHARGED_WORK: u64 = 1 << 20;
const UNCHARGED_WORK_PER_HEADER: u64 = 16;
const MAX_SNAPPY_INFLATED_BYTES: usize = 256 << 20;
const MAX_SNAPPY_BLOCK_BYTES: u64 = 320 << 20;
const SCAN_BUFFER_BYTES: usize = 64 << 10;
pub(super) const MAX_DECLARED_ELEMENTS: u64 = 1 << 26;

struct Counted<R> {
    inner: R,
    bytes: u64,
}

impl<R: Read> Read for Counted<R> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let length = self.inner.read(out)?;
        self.bytes += length as u64;
        Ok(length)
    }
}

pub(super) enum Oversized {
    Value(usize),
    Items(usize),
    NotUtf8 {
        column: String,
        row: u64,
    },
    Declared {
        elements: u64,
        bytes: u64,
        zero_size: bool,
    },
}

struct Charge {
    limit: u64,
    zero_size: bool,
    rows: usize,
    elements: u64,
    bytes: u64,
    peak: u64,
}

struct Scan {
    text: bool,
    trail: Vec<String>,
    charge: Option<Charge>,
    work: u64,
    allowance: u64,
}

impl Scan {
    fn grant(&mut self, bytes: u64) {
        if self.charge.is_none() {
            self.allowance = self
                .allowance
                .saturating_add(bytes.saturating_mul(UNCHARGED_WORK_PER_HEADER));
        }
    }

    fn spend(&mut self, count: u64) -> Walk {
        if self.charge.is_some() {
            return Ok(());
        }
        self.allowance = self.allowance.saturating_add(UNCHARGED_WORK_PER_HEADER);
        self.work = self.work.saturating_add(count);
        if self.work > self.allowance {
            return Err(None);
        }
        Ok(())
    }

    fn charge(&mut self, count: u64, size: u64) -> Walk {
        let Some(charge) = &mut self.charge else {
            return Ok(());
        };
        charge.elements = charge.elements.saturating_add(count);
        charge.bytes = charge.bytes.saturating_add(size);
        charge.peak = charge.peak.max(charge.bytes);
        if charge.elements > MAX_DECLARED_ELEMENTS {
            return Err(Some(Oversized::Declared {
                elements: charge.elements,
                bytes: charge.bytes,
                zero_size: charge.zero_size,
            }));
        }
        Ok(())
    }

    fn row_done(&mut self) {
        if let Some(charge) = &mut self.charge {
            charge.rows += 1;
            if charge.rows == BATCH_SIZE {
                (charge.rows, charge.elements, charge.bytes) = (0, 0, 0);
            }
        }
    }
}

type Walk = Result<(), Option<Oversized>>;

fn long(mut reader: &mut dyn Read) -> Result<i64, Option<Oversized>> {
    read_long(&mut reader).ok_or(None)
}

fn read_fixed<const N: usize>(reader: &mut dyn Read) -> Walk {
    reader.read_exact(&mut [0u8; N]).map_err(|_| None)
}

fn skip(reader: &mut dyn Read, length: u64) -> Walk {
    match length {
        0 => return Ok(()),
        1 => return read_fixed::<1>(reader),
        4 => return read_fixed::<4>(reader),
        8 => return read_fixed::<8>(reader),
        12 => return read_fixed::<12>(reader),
        _ => {}
    }
    match std::io::copy(&mut (&mut *reader).take(length), &mut std::io::sink()) {
        Ok(copied) if copied == length => Ok(()),
        _ => Err(None),
    }
}

fn skip_bytes(reader: &mut dyn Read) -> Walk {
    let length = usize::try_from(long(reader)?).map_err(|_| None)?;
    if length > MAX_AVRO_ALLOCATION_BYTES {
        return Err(Some(Oversized::Value(length)));
    }
    skip(reader, length as u64)
}

fn skip_string(reader: &mut dyn Read, scan: &Scan) -> Walk {
    if !scan.text {
        return skip_bytes(reader);
    }
    let length = usize::try_from(long(reader)?).map_err(|_| None)?;
    if length > MAX_AVRO_ALLOCATION_BYTES {
        return Err(None);
    }
    let mut bytes = vec![0; length.min(MAX_AVRO_ALLOCATION_BYTES)];
    reader.read_exact(&mut bytes).map_err(|_| None)?;
    match std::str::from_utf8(&bytes) {
        Ok(_) => Ok(()),
        Err(_) => Err(Some(Oversized::NotUtf8 {
            column: scan.trail.join("."),
            row: 0,
        })),
    }
}

fn skip_items(
    reader: &mut dyn Read,
    scan: &mut Scan,
    entry_size: usize,
    mut each: impl FnMut(&mut dyn Read, &mut Scan) -> Walk,
) -> Walk {
    let mut total = 0usize;
    loop {
        let declared = long(reader)?;
        if declared == 0 {
            return Ok(());
        }
        if declared < 0 {
            long(reader)?;
        }
        let length = usize::try_from(declared.checked_abs().ok_or(None)?).map_err(|_| None)?;
        if length > MAX_AVRO_ALLOCATION_BYTES {
            return Err(Some(Oversized::Items(length)));
        }
        total = total.checked_add(length).ok_or(None)?;
        if total.checked_mul(entry_size).ok_or(None)? > MAX_AVRO_ALLOCATION_BYTES {
            return Err(Some(Oversized::Items(total)));
        }
        scan.charge(
            length as u64,
            (length as u64).saturating_mul(entry_size as u64),
        )?;
        scan.spend(length as u64)?;
        for _ in 0..length {
            each(reader, scan)?;
        }
    }
}

fn walk(
    schema: &Schema,
    names: &NamesRef,
    namespace: NamespaceRef,
    reader: &mut dyn Read,
    scan: &mut Scan,
) -> Walk {
    #[cfg(test)]
    WALK_STEPS.with(|steps| steps.set(steps.get() + 1));
    match schema {
        Schema::Null => Ok(()),
        Schema::Boolean => skip(reader, 1),
        Schema::Float => skip(reader, 4),
        Schema::Double => skip(reader, 8),
        Schema::Duration(_) => skip(reader, 12),
        Schema::Fixed(fixed)
        | Schema::Uuid(UuidSchema::Fixed(fixed))
        | Schema::Decimal(DecimalSchema {
            inner: InnerDecimalSchema::Fixed(fixed),
            ..
        }) => skip(reader, fixed.size as u64),
        Schema::String => skip_string(reader, scan),
        Schema::Bytes
        | Schema::BigDecimal
        | Schema::Uuid(UuidSchema::Bytes | UuidSchema::String)
        | Schema::Decimal(DecimalSchema {
            inner: InnerDecimalSchema::Bytes,
            ..
        }) => skip_bytes(reader),
        Schema::Array(array) => skip_items(reader, scan, size_of::<Value>(), |reader, scan| {
            walk(&array.items, names, namespace, reader, scan)
        }),
        Schema::Map(map) => skip_items(
            reader,
            scan,
            size_of::<(String, Value)>(),
            |reader, scan| {
                skip_string(reader, scan)?;
                walk(&map.types, names, namespace, reader, scan)
            },
        ),
        Schema::Union(union) => {
            let index = usize::try_from(long(reader)?).map_err(|_| None)?;
            let variant = union.variants().get(index).ok_or(None)?;
            walk(variant, names, namespace, reader, scan)
        }
        Schema::Record(record) => {
            let name = record.name.fully_qualified_name(namespace);
            let names_len: usize = record.fields.iter().map(|field| field.name.len()).sum();
            scan.charge(
                record.fields.len() as u64,
                (record.fields.len() * size_of::<(String, Value)>() + names_len) as u64,
            )?;
            record.fields.iter().try_for_each(|field| {
                scan.trail.push(field.name.clone());
                let walked = walk(&field.schema, names, name.namespace(), reader, scan);
                scan.trail.pop();
                walked
            })
        }
        Schema::Ref { name } => {
            let name = name.fully_qualified_name(namespace);
            #[cfg(test)]
            super::schema::charge(name.fullname(None).len());
            let resolved = names.get(&*name).ok_or(None)?;
            walk(resolved, names, name.namespace(), reader, scan)
        }
        _ => long(reader).map(drop),
    }
}

pub(super) fn oversized_value(path: &Path) -> Option<Oversized> {
    scan(path, false, None)
}

pub(super) fn invalid_text(path: &Path) -> Option<Oversized> {
    scan(path, true, None)
}

pub(super) fn declared_over_budget(path: &Path, limit: u64) -> Option<(u64, u64, bool)> {
    match scan(path, false, Some(limit))? {
        Oversized::Declared {
            elements,
            bytes,
            zero_size,
        } => Some((elements, bytes, zero_size)),
        _ => None,
    }
}

fn is_zero_size(schema: &Schema, names: &NamesRef, namespace: NamespaceRef, depth: u32) -> bool {
    if depth >= crate::nested::MAX_NESTED_DEPTH {
        return true;
    }
    match schema {
        Schema::Null => true,
        Schema::Fixed(fixed)
        | Schema::Uuid(UuidSchema::Fixed(fixed))
        | Schema::Decimal(DecimalSchema {
            inner: InnerDecimalSchema::Fixed(fixed),
            ..
        }) => fixed.size == 0,
        Schema::Record(record) => {
            let name = record.name.fully_qualified_name(namespace);
            record
                .fields
                .iter()
                .all(|field| is_zero_size(&field.schema, names, name.namespace(), depth + 1))
        }
        Schema::Ref { name } => {
            let name = name.fully_qualified_name(namespace);
            names
                .get(&*name)
                .is_some_and(|found| is_zero_size(found, names, name.namespace(), depth + 1))
        }
        _ => false,
    }
}

fn repeats_zero_size(
    schema: &Schema,
    names: &NamesRef,
    namespace: NamespaceRef,
    depth: u32,
) -> bool {
    if depth >= crate::nested::MAX_NESTED_DEPTH {
        return true;
    }
    let inner = |schema: &Schema| repeats_zero_size(schema, names, namespace, depth + 1);
    match schema {
        Schema::Array(array) => {
            is_zero_size(&array.items, names, namespace, 0) || inner(&array.items)
        }
        Schema::Map(map) => is_zero_size(&map.types, names, namespace, 0) || inner(&map.types),
        Schema::Union(union) => union.variants().iter().any(inner),
        Schema::Record(record) => {
            let name = record.name.fully_qualified_name(namespace);
            record
                .fields
                .iter()
                .any(|field| repeats_zero_size(&field.schema, names, name.namespace(), depth + 1))
        }
        _ => false,
    }
}

fn min_bytes(schema: &Schema, names: &NamesRef, namespace: NamespaceRef, depth: u32) -> u64 {
    if depth >= crate::nested::MAX_NESTED_DEPTH {
        return u64::MAX;
    }
    match schema {
        Schema::Null => 0,
        Schema::Float => 4,
        Schema::Double => 8,
        Schema::Duration(_) => 12,
        Schema::Fixed(fixed)
        | Schema::Uuid(UuidSchema::Fixed(fixed))
        | Schema::Decimal(DecimalSchema {
            inner: InnerDecimalSchema::Fixed(fixed),
            ..
        }) => fixed.size as u64,
        Schema::Union(union) => union
            .variants()
            .iter()
            .map(|variant| min_bytes(variant, names, namespace, depth + 1))
            .min()
            .unwrap_or(0)
            .saturating_add(1),
        Schema::Record(record) => {
            let name = record.name.fully_qualified_name(namespace);
            record.fields.iter().fold(0u64, |sum, field| {
                sum.saturating_add(min_bytes(&field.schema, names, name.namespace(), depth + 1))
            })
        }
        Schema::Ref { name } => {
            let name = name.fully_qualified_name(namespace);
            names.get(&*name).map_or(u64::MAX, |found| {
                min_bytes(found, names, name.namespace(), depth + 1)
            })
        }
        _ => 1,
    }
}

fn is_small_item(schema: &Schema, names: &NamesRef, namespace: NamespaceRef) -> bool {
    let resolved = match schema {
        Schema::Ref { name } => names.get(&*name.fully_qualified_name(namespace)).copied(),
        other => Some(other),
    };
    resolved.is_some_and(|found| !matches!(found, Schema::Record(_)))
        && min_bytes(schema, names, namespace, 0) <= 1
}

fn nests_small_items(
    schema: &Schema,
    names: &NamesRef,
    namespace: NamespaceRef,
    inside_items: bool,
    depth: u32,
) -> bool {
    if depth >= crate::nested::MAX_NESTED_DEPTH {
        return true;
    }
    let inner =
        |schema: &Schema, inside| nests_small_items(schema, names, namespace, inside, depth + 1);
    match schema {
        Schema::Array(array) => {
            inside_items && is_small_item(&array.items, names, namespace)
                || inner(&array.items, true)
        }
        Schema::Map(map) => {
            inside_items && is_small_item(&map.types, names, namespace) || inner(&map.types, true)
        }
        Schema::Union(union) => union
            .variants()
            .iter()
            .any(|variant| inner(variant, inside_items)),
        Schema::Record(record) => {
            let name = record.name.fully_qualified_name(namespace);
            record.fields.iter().any(|field| {
                nests_small_items(
                    &field.schema,
                    names,
                    name.namespace(),
                    inside_items,
                    depth + 1,
                )
            })
        }
        Schema::Ref { name } => {
            let name = name.fully_qualified_name(namespace);
            names.get(&*name).is_none_or(|found| {
                nests_small_items(found, names, name.namespace(), inside_items, depth + 1)
            })
        }
        _ => false,
    }
}

fn charge_per_byte(schema: &Schema, names: &NamesRef, namespace: NamespaceRef, depth: u32) -> u64 {
    if depth >= crate::nested::MAX_NESTED_DEPTH {
        return u64::MAX;
    }
    let inner = |schema: &Schema| charge_per_byte(schema, names, namespace, depth + 1);
    match schema {
        Schema::Array(array) => inner(&array.items),
        Schema::Map(map) => inner(&map.types),
        Schema::Union(union) => union
            .variants()
            .iter()
            .fold(0u64, |sum, variant| sum.saturating_add(inner(variant))),
        Schema::Record(record) => {
            let name = record.name.fully_qualified_name(namespace);
            let names_len: usize = record.fields.iter().map(|field| field.name.len()).sum();
            record.fields.iter().fold(
                (record.fields.len() * size_of::<(String, Value)>() + names_len) as u64,
                |sum, field| {
                    sum.saturating_add(charge_per_byte(
                        &field.schema,
                        names,
                        name.namespace(),
                        depth + 1,
                    ))
                },
            )
        }
        Schema::Ref { name } => {
            let name = name.fully_qualified_name(namespace);
            names.get(&*name).map_or(u64::MAX, |found| {
                charge_per_byte(found, names, name.namespace(), depth + 1)
            })
        }
        _ => 0,
    }
}

fn heaviest_batch_bytes(file: &mut BufReader<File>) -> Option<u64> {
    let batch = BATCH_SIZE as u64;
    let (mut rows, mut open_batch, mut open_bytes, mut heaviest) = (0u64, 0u64, 0u64, 0u64);
    loop {
        let Some(count) = read_long(file) else {
            return file_ended(file).then_some(heaviest.max(open_bytes));
        };
        let count = u64::try_from(count).ok()?;
        let size = u64::try_from(read_long(file)?).ok()?;
        file.seek_relative(i64::try_from(size.checked_add(16)?).ok()?)
            .ok()?;
        if count == 0 {
            continue;
        }
        let first = rows / batch;
        let last = rows.checked_add(count)?.checked_sub(1)? / batch;
        rows += count;
        if first == open_batch {
            open_bytes = open_bytes.saturating_add(size);
        } else {
            heaviest = heaviest.max(open_bytes);
            open_batch = first;
            open_bytes = size;
        }
        if last > first {
            heaviest = heaviest.max(open_bytes).max(size);
            open_batch = last;
            open_bytes = size;
        }
    }
}

fn file_ended(file: &mut BufReader<File>) -> bool {
    file.fill_buf().is_ok_and(|rest| rest.is_empty())
}

fn scan(path: &Path, text: bool, limit: Option<u64>) -> Option<Oversized> {
    let mut file = BufReader::new(File::open(path).ok()?);
    file.seek_relative(4).ok()?;
    let (mut schema, mut codec) = (Vec::new(), Vec::new());
    loop {
        let mut entries = read_long(&mut file)?;
        if entries == 0 {
            break;
        }
        if entries < 0 {
            read_long(&mut file)?;
            entries = entries.checked_neg()?;
        }
        for _ in 0..entries {
            let key = read_bytes(&mut file, MAX_AVRO_ALLOCATION_BYTES as u64)?;
            let value = read_bytes(&mut file, MAX_AVRO_ALLOCATION_BYTES as u64)?;
            match key.as_slice() {
                b"avro.schema" => schema = value,
                b"avro.codec" => codec = value,
                _ => {}
            }
        }
    }
    file.seek_relative(16).ok()?;
    let schema = names::parse(std::str::from_utf8(&schema).ok()?)?;
    let resolved = ResolvedSchema::try_from(&schema).ok()?;
    let zero_size = repeats_zero_size(&schema, resolved.get_names(), None, 0);
    if let Some(limit) = limit {
        if !zero_size {
            if !nests_small_items(&schema, resolved.get_names(), None, false, 0) {
                return None;
            }
            if matches!(codec.as_slice(), b"" | b"null") {
                let factor = charge_per_byte(&schema, resolved.get_names(), None, 0)
                    .saturating_add(size_of::<(String, Value)>() as u64);
                let ceiling =
                    limit.min(MAX_DECLARED_ELEMENTS.saturating_mul(size_of::<Value>() as u64));
                let start = file.stream_position().ok()?;
                let bound = heaviest_batch_bytes(&mut file);
                file.seek(SeekFrom::Start(start)).ok()?;
                if bound.is_some_and(|bytes| bytes.saturating_mul(factor) <= ceiling) {
                    return None;
                }
            }
        }
    }
    let mut scan = Scan {
        work: 0,
        allowance: BASE_UNCHARGED_WORK,
        text,
        trail: Vec::new(),
        charge: limit.map(|limit| Charge {
            limit,
            zero_size,
            rows: 0,
            elements: 0,
            bytes: 0,
            peak: 0,
        }),
    };
    let found = blocks(&mut file, &codec, &schema, resolved.get_names(), &mut scan);
    let Some(charge) = &scan.charge else {
        return found;
    };
    match found {
        Some(Oversized::Declared { elements, .. }) => Some(Oversized::Declared {
            elements,
            bytes: charge.peak,
            zero_size,
        }),
        _ if charge.peak > charge.limit => Some(Oversized::Declared {
            elements: charge.elements,
            bytes: charge.peak,
            zero_size,
        }),
        found => found,
    }
}

fn blocks(
    file: &mut BufReader<File>,
    codec: &[u8],
    schema: &Schema,
    names: &NamesRef,
    scan: &mut Scan,
) -> Option<Oversized> {
    let mut row = 0u64;
    loop {
        let count = u64::try_from(read_long(file)?).ok()?;
        let size = u64::try_from(read_long(file)?).ok()?;
        let start = file.stream_position().ok()?;
        let mut records = Counted {
            inner: BufReader::with_capacity(
                SCAN_BUFFER_BYTES,
                decoder(codec, (&mut *file).take(size))?,
            ),
            bytes: 0,
        };
        let capped = scan.charge.is_none() && count > MAX_SCANNED_RECORDS;
        scan.grant(size);
        if let Err(found) = scan.spend(if capped { MAX_SCANNED_RECORDS } else { count }) {
            return found;
        }
        for _ in 0..if capped { MAX_SCANNED_RECORDS } else { count } {
            if let Err(found) = walk(schema, names, None, &mut records, scan) {
                return found.map(|found| match found {
                    Oversized::NotUtf8 { column, .. } => Oversized::NotUtf8 {
                        column,
                        row: row + 1,
                    },
                    other => other,
                });
            }
            row += 1;
            scan.row_done();
            if records.bytes > MAX_AVRO_ALLOCATION_BYTES as u64 {
                return None;
            }
        }
        if capped {
            return None;
        }
        drop(records);
        file.seek(SeekFrom::Start(start.checked_add(size)?.checked_add(16)?))
            .ok()?;
    }
}

fn decoder<'a>(codec: &[u8], body: impl Read + 'a) -> Option<Box<dyn Read + 'a>> {
    Some(match codec {
        b"" | b"null" => Box::new(body),
        b"deflate" => Box::new(flate2::read::DeflateDecoder::new(body)),
        b"zstandard" => Box::new(zstd::Decoder::new(body).ok()?),
        b"snappy" => {
            let mut raw = Vec::new();
            body.take(MAX_SNAPPY_BLOCK_BYTES + 1)
                .read_to_end(&mut raw)
                .ok()?;
            if raw.len() as u64 > MAX_SNAPPY_BLOCK_BYTES {
                return None;
            }
            let raw = raw.get(..raw.len().checked_sub(4)?)?;
            snap::raw::decompress_len(raw)
                .ok()
                .filter(|&length| length <= MAX_SNAPPY_INFLATED_BYTES)?;
            Box::new(Cursor::new(
                snap::raw::Decoder::new().decompress_vec(raw).ok()?,
            ))
        }
        _ => return None,
    })
}
