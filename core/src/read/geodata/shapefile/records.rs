use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::refuse;
use super::rings::polygons;
use crate::read::geodata::model::{Dropped, Geometry, Position, Vertices};
use crate::read::guard::{charged_read_exact, Budget};
use crate::IqlebError;

pub(super) const MAX_RECORD_BYTES: u64 = 256 * 1024 * 1024;
const HEADER_BYTES: u64 = 100;
const FILE_CODE: i32 = 9994;
const VERSION: i32 = 1000;
const NO_DATA: f64 = -1.0e38;
const EXPANSION: u64 = 12;
const MULTIPATCH: i32 = 31;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Point,
    PolyLine,
    Polygon,
    MultiPoint,
}

#[derive(Clone, Copy)]
struct ShapeType {
    kind: Kind,
    has_z: bool,
    has_m: bool,
}

fn shape_type(code: i32) -> Result<ShapeType, String> {
    let (kind, has_z, has_m) = match code {
        1 => (Kind::Point, false, false),
        3 => (Kind::PolyLine, false, false),
        5 => (Kind::Polygon, false, false),
        8 => (Kind::MultiPoint, false, false),
        11 => (Kind::Point, true, true),
        13 => (Kind::PolyLine, true, true),
        15 => (Kind::Polygon, true, true),
        18 => (Kind::MultiPoint, true, true),
        21 => (Kind::Point, false, true),
        23 => (Kind::PolyLine, false, true),
        25 => (Kind::Polygon, false, true),
        28 => (Kind::MultiPoint, false, true),
        MULTIPATCH => return Err("shape type 31 is MultiPatch, which Iqleb does not read".into()),
        other => return Err(format!("shape type {other} is not one Iqleb reads")),
    };
    Ok(ShapeType { kind, has_z, has_m })
}

fn be_i32(bytes: &[u8], at: usize) -> i32 {
    i32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn le_i32(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

pub(super) fn read_header(file: &mut File, path: &Path, part: &str) -> Result<i32, IqlebError> {
    let len = file.metadata().map_err(|e| IqlebError::io(path, e))?.len();
    let mut head = [0u8; HEADER_BYTES as usize];
    file.seek(SeekFrom::Start(0))
        .map_err(|e| IqlebError::io(path, e))?;
    file.read_exact(&mut head)
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::UnexpectedEof => {
                refuse(path, format!("its {part} ends inside the 100-byte header"))
            }
            _ => IqlebError::io(path, error),
        })?;
    if be_i32(&head, 0) != FILE_CODE {
        return Err(refuse(
            path,
            format!(
                "its {part} starts with file code {}, not {FILE_CODE}",
                be_i32(&head, 0)
            ),
        ));
    }
    if le_i32(&head, 28) != VERSION {
        return Err(refuse(
            path,
            format!(
                "its {part} has version {}, not {VERSION}",
                le_i32(&head, 28)
            ),
        ));
    }
    let declared = u64::from(u32::from_be_bytes([head[24], head[25], head[26], head[27]])) * 2;
    if declared != len {
        return Err(refuse(
            path,
            format!("its {part} header declares {declared} bytes and the file holds {len}"),
        ));
    }
    Ok(le_i32(&head, 32))
}

pub(super) fn check_file_type(path: &Path, code: i32) -> Result<(), IqlebError> {
    shape_type(code)
        .map(drop)
        .map_err(|detail| refuse(path, format!("its {detail}")))
}

pub(super) fn index_records(shx: &Path, len: u64) -> Result<u64, IqlebError> {
    let body = len - HEADER_BYTES;
    if !body.is_multiple_of(8) {
        return Err(refuse(shx, "its index ends inside an entry"));
    }
    Ok(body / 8)
}

#[cfg(test)]
thread_local! {
    static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

struct Entry {
    offset: u64,
    bytes: u64,
}

struct Index {
    reader: BufReader<File>,
    path: PathBuf,
    shp_len: u64,
}

impl Index {
    fn next(&mut self, number: u64) -> Result<Entry, IqlebError> {
        let mut raw = [0u8; 8];
        self.reader
            .read_exact(&mut raw)
            .map_err(|e| IqlebError::io(&self.path, e))?;
        let offset = u64::from(u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]])) * 2;
        let bytes = u64::from(u32::from_be_bytes([raw[4], raw[5], raw[6], raw[7]])) * 2;
        let end = offset.saturating_add(8).saturating_add(bytes);
        if offset < HEADER_BYTES || end > self.shp_len {
            return Err(refuse(
                &self.path,
                format!(
                    "index entry {number} places a record of {bytes} bytes at {offset}, beyond the {}-byte .shp",
                    self.shp_len
                ),
            ));
        }
        if !(4..=MAX_RECORD_BYTES).contains(&bytes) {
            return Err(refuse(
                &self.path,
                format!(
                    "index entry {number} lists a record of {bytes} bytes, outside 4 to {MAX_RECORD_BYTES}"
                ),
            ));
        }
        Ok(Entry { offset, bytes })
    }
}

pub(super) struct Decoded {
    pub(super) geometry: Option<Geometry>,
    pub(super) dropped: Dropped,
    pub(super) orphan_rings: u64,
}

pub(super) struct Shapes {
    index: Index,
    shp: BufReader<File>,
    position: u64,
    unread: u64,
    file_type: i32,
    budget: Budget,
    path: PathBuf,
    number: u64,
}

impl Shapes {
    pub(super) fn open(
        shp: &Path,
        shx: &Path,
        file_type: i32,
        budget: &Budget,
    ) -> Result<Self, IqlebError> {
        let shp_file = File::open(shp).map_err(|e| IqlebError::io(shp, e))?;
        let shp_len = shp_file
            .metadata()
            .map_err(|e| IqlebError::io(shp, e))?
            .len();
        let mut shx_file = File::open(shx).map_err(|e| IqlebError::io(shx, e))?;
        shx_file
            .seek(SeekFrom::Start(HEADER_BYTES))
            .map_err(|e| IqlebError::io(shx, e))?;
        Ok(Self {
            index: Index {
                reader: BufReader::new(shx_file),
                path: shx.to_path_buf(),
                shp_len,
            },
            shp: BufReader::new(shp_file),
            position: 0,
            unread: shp_len.saturating_sub(HEADER_BYTES),
            file_type,
            budget: budget.clone(),
            path: shp.to_path_buf(),
            number: 0,
        })
    }

    pub(super) fn skip(&mut self) -> Result<(), IqlebError> {
        self.number += 1;
        self.index.next(self.number).map(drop)
    }

    pub(super) fn next(&mut self, vertices: &mut Vertices) -> Result<Decoded, IqlebError> {
        self.number += 1;
        let number = self.number;
        let entry = self.index.next(number)?;
        let fail = |detail: String| refuse(&self.path, format!("record {number}: {detail}"));
        let delta = entry.offset as i64 - self.position as i64;
        self.shp
            .seek_relative(delta)
            .map_err(|e| IqlebError::io(&self.path, e))?;
        let mut head = [0u8; 8];
        self.shp
            .read_exact(&mut head)
            .map_err(|e| IqlebError::io(&self.path, e))?;
        let declared = u64::from(u32::from_be_bytes([head[4], head[5], head[6], head[7]])) * 2;
        if declared != entry.bytes {
            return Err(fail(format!(
                "it declares {declared} bytes and the index lists {}",
                entry.bytes
            )));
        }
        self.unread = self
            .unread
            .checked_sub(8 + entry.bytes)
            .ok_or_else(|| fail("the index does not match the .shp".into()))?;
        #[cfg(test)]
        STEPS.with(|steps| steps.set(steps.get() + entry.bytes));
        let content = charged_read_exact(
            &mut self.shp,
            &self.budget,
            "a Shapefile record",
            entry.bytes,
        )?;
        self.position = entry.offset + 8 + entry.bytes;
        let _working = self.budget.reserve(
            "a Shapefile geometry",
            entry.bytes.saturating_mul(EXPANSION),
        )?;
        decode(&content, self.file_type, vertices).map_err(fail)
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn remaining(&self) -> u64 {
        (self.bytes.len() - self.at) as u64
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self
            .at
            .checked_add(count)
            .filter(|end| *end <= self.bytes.len())
            .ok_or_else(|| "it ends inside a field".to_owned())?;
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }

    fn i32(&mut self) -> Result<i32, String> {
        let bytes = self.take(4)?;
        Ok(le_i32(bytes, 0))
    }

    fn f64(&mut self) -> Result<f64, String> {
        let bytes = self.take(8)?;
        let mut raw = [0u8; 8];
        raw.copy_from_slice(bytes);
        Ok(f64::from_le_bytes(raw))
    }

    fn count(&mut self, what: &str) -> Result<usize, String> {
        let raw = self.i32()?;
        usize::try_from(raw).map_err(|_| format!("it declares {raw} {what}"))
    }
}

fn finite(value: f64, what: &str) -> Result<f64, String> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(format!("{what} is not a finite number"))
    }
}

fn measure(value: f64) -> Option<f64> {
    (value.is_finite() && value >= NO_DATA).then_some(value)
}

fn read_xy(reader: &mut Reader) -> Result<Position, String> {
    Ok(Position {
        x: finite(reader.f64()?, "an X coordinate")?,
        y: finite(reader.f64()?, "a Y coordinate")?,
        z: None,
        m: None,
    })
}

fn read_block(reader: &mut Reader, count: usize) -> Result<Vec<f64>, String> {
    reader.take(16)?;
    let mut values = Vec::new();
    for _ in 0..count {
        values.push(reader.f64()?);
    }
    Ok(values)
}

fn read_points(reader: &mut Reader, count: usize) -> Result<Vec<Position>, String> {
    let mut points = Vec::new();
    for _ in 0..count {
        points.push(read_xy(reader)?);
    }
    Ok(points)
}

fn attach_z_and_m(
    reader: &mut Reader,
    points: &mut [Position],
    shape: ShapeType,
) -> Result<(), String> {
    let count = points.len();
    if shape.has_z {
        for (point, z) in points.iter_mut().zip(read_block(reader, count)?) {
            point.z = Some(finite(z, "an elevation")?);
        }
    }
    if (shape.has_z || shape.has_m) && reader.remaining() >= 16 + 8 * count as u64 {
        for (point, m) in points.iter_mut().zip(read_block(reader, count)?) {
            point.m = measure(m);
        }
    }
    if reader.remaining() != 0 {
        return Err(format!(
            "{} bytes follow its last value",
            reader.remaining()
        ));
    }
    Ok(())
}

fn decode_point(reader: &mut Reader, shape: ShapeType) -> Result<Geometry, String> {
    let mut point = read_xy(reader)?;
    if shape.has_z {
        point.z = Some(finite(reader.f64()?, "an elevation")?);
    }
    if (shape.has_z || shape.has_m) && reader.remaining() >= 8 {
        point.m = measure(reader.f64()?);
    }
    if reader.remaining() != 0 {
        return Err(format!(
            "{} bytes follow its last value",
            reader.remaining()
        ));
    }
    Ok(Geometry::Point(Some(point)))
}

fn decode_multipoint(
    reader: &mut Reader,
    shape: ShapeType,
    vertices: &mut Vertices,
) -> Result<Geometry, String> {
    reader.take(32)?;
    let count = reader.count("points")?;
    if count as u64 > reader.remaining() / 16 {
        return Err(format!(
            "it declares {count} points, more than the {} bytes left hold",
            reader.remaining()
        ));
    }
    vertices.add(count)?;
    let mut points = read_points(reader, count)?;
    attach_z_and_m(reader, &mut points, shape)?;
    Ok(Geometry::MultiPoint(points))
}

fn decode_parted(
    reader: &mut Reader,
    shape: ShapeType,
    vertices: &mut Vertices,
) -> Result<Vec<Vec<Position>>, String> {
    reader.take(32)?;
    let part_count = reader.count("parts")?;
    let point_count = reader.count("points")?;
    let needed = (part_count as u64) * 4 + (point_count as u64) * 16;
    if needed > reader.remaining() {
        return Err(format!(
            "it declares {part_count} parts and {point_count} points, which need {needed} bytes, and {} are left",
            reader.remaining()
        ));
    }
    vertices.add(point_count)?;
    let mut starts = Vec::new();
    for _ in 0..part_count {
        starts.push(reader.i32()?);
    }
    let mut previous: Option<usize> = None;
    for start in &starts {
        let start = usize::try_from(*start)
            .ok()
            .filter(|start| *start < point_count)
            .ok_or_else(|| {
                format!("a part starts at point {start}, outside its {point_count} points")
            })?;
        let expected = previous.map_or(0, |p| p + 1);
        if start < expected || (previous.is_none() && start != 0) {
            return Err(format!(
                "a part starts at point {start}, not after the previous part (or at 0 for the first)"
            ));
        }
        previous = Some(start);
    }
    let mut points = read_points(reader, point_count)?;
    attach_z_and_m(reader, &mut points, shape)?;
    let mut parts = Vec::new();
    for (index, start) in starts.iter().enumerate() {
        let from = *start as usize;
        let to = starts
            .get(index + 1)
            .map_or(point_count, |next| *next as usize);
        parts.push(points[from..to].to_vec());
    }
    Ok(parts)
}

fn decode(content: &[u8], file_type: i32, vertices: &mut Vertices) -> Result<Decoded, String> {
    let mut reader = Reader {
        bytes: content,
        at: 0,
    };
    let code = reader.i32()?;
    let mut decoded = Decoded {
        geometry: None,
        dropped: Dropped::default(),
        orphan_rings: 0,
    };
    if code == 0 {
        return Ok(decoded);
    }
    if code != file_type {
        return Err(format!(
            "its shape type {code} differs from the file's type {file_type}"
        ));
    }
    let shape = shape_type(code)?;
    let mut geometry = match shape.kind {
        Kind::Point => {
            vertices.add(1)?;
            decode_point(&mut reader, shape)?
        }
        Kind::MultiPoint => decode_multipoint(&mut reader, shape, vertices)?,
        Kind::PolyLine => {
            let mut parts = decode_parted(&mut reader, shape, vertices)?;
            if parts.len() > 1 {
                Geometry::MultiLineString(parts)
            } else {
                Geometry::LineString(parts.pop().unwrap_or_default())
            }
        }
        Kind::Polygon => {
            let rings = decode_parted(&mut reader, shape, vertices)?;
            let (mut polygons, orphans) = polygons(rings)?;
            decoded.orphan_rings = orphans;
            if polygons.len() > 1 {
                Geometry::MultiPolygon(polygons)
            } else {
                Geometry::Polygon(polygons.pop().unwrap_or_default())
            }
        }
    };
    decoded.dropped = geometry.normalize();
    decoded.geometry = Some(geometry);
    Ok(decoded)
}

#[cfg(test)]
mod tests;
