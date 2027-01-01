use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use super::typed::is_kml_time;
use super::xml::{attribute, escape, number, text_of};
use super::{for_each_row, io, refusal, Row, Tally};
use crate::format::OutputFormat;
use crate::progress::{Progress, ProgressThrottle};
use crate::read::geodata::model::{Geometry, Position};
use crate::read::BatchSource;
use crate::write::Destination;
use crate::IqlebError;

fn tuple(p: &Position, tally: &mut Tally) -> String {
    if p.m.is_some() {
        tally.dropped_m += 1;
    }
    match p.z {
        Some(z) => format!("{},{},{}", number(p.x), number(p.y), number(z)),
        None => format!("{},{}", number(p.x), number(p.y)),
    }
}

fn coordinates(list: &[Position], tally: &mut Tally) -> String {
    let tuples: Vec<String> = list.iter().map(|p| tuple(p, tally)).collect();
    format!("<coordinates>{}</coordinates>", tuples.join(" "))
}

fn point(p: &Position, tally: &mut Tally) -> String {
    format!(
        "<Point>{}</Point>",
        coordinates(std::slice::from_ref(p), tally)
    )
}

fn line(l: &[Position], tally: &mut Tally) -> String {
    if l.is_empty() {
        return String::new();
    }
    format!("<LineString>{}</LineString>", coordinates(l, tally))
}

fn ring(list: &[Position], tally: &mut Tally) -> String {
    format!("<LinearRing>{}</LinearRing>", coordinates(list, tally))
}

fn polygon(rings: &[Vec<Position>], tally: &mut Tally) -> String {
    if rings.iter().all(Vec::is_empty) {
        return String::new();
    }
    let mut out = String::from("<Polygon>");
    for (index, r) in rings.iter().enumerate() {
        if index > 0 && r.is_empty() {
            continue;
        }
        let tag = if index == 0 {
            "outerBoundaryIs"
        } else {
            "innerBoundaryIs"
        };
        out.push_str(&format!("<{tag}>{}</{tag}>", ring(r, tally)));
    }
    out.push_str("</Polygon>");
    out
}

fn geometry(g: &Geometry, tally: &mut Tally) -> String {
    match g {
        Geometry::Point(None) => String::new(),
        Geometry::Point(Some(p)) => point(p, tally),
        Geometry::LineString(l) => line(l, tally),
        Geometry::Polygon(r) => polygon(r, tally),
        Geometry::MultiPoint(points) => multi(points.iter().map(|p| point(p, tally)).collect()),
        Geometry::MultiLineString(lines) => multi(lines.iter().map(|l| line(l, tally)).collect()),
        Geometry::MultiPolygon(polygons) => {
            multi(polygons.iter().map(|r| polygon(r, tally)).collect())
        }
        Geometry::Collection(parts) => multi(parts.iter().map(|p| geometry(p, tally)).collect()),
    }
}

fn multi(parts: Vec<String>) -> String {
    let parts: Vec<String> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        String::new()
    } else {
        format!("<MultiGeometry>{}</MultiGeometry>", parts.concat())
    }
}

fn placemark(row: Row, tally: &mut Tally) -> (Vec<String>, String) {
    let mut folder = Vec::new();
    let mut name = None;
    let mut description = None;
    let mut stamp = None;
    let mut span = (None, None);
    let mut extended = String::new();
    let stamp_column = row
        .cells
        .iter()
        .find(|(column, _)| matches!(column.as_str(), "timestamp" | "time"))
        .filter(|(_, value)| is_kml_time(&text_of(value)))
        .map(|(column, _)| column);
    for (column, value) in &row.cells {
        let text = text_of(value);
        match column.as_str() {
            "folder" if !text.trim().is_empty() => {
                folder = text.split('/').map(str::to_owned).collect()
            }
            "name" => name = Some(text),
            "description" | "desc" if description.is_none() => description = Some(text),
            _ if stamp_column == Some(column) => stamp = Some(text),
            "begin" if stamp_column.is_none() && is_kml_time(&text) => span.0 = Some(text),
            "end" if stamp_column.is_none() && is_kml_time(&text) => span.1 = Some(text),
            _ => extended.push_str(&format!(
                "<Data name=\"{}\"><value>{}</value></Data>",
                attribute(column, tally),
                escape(&text, tally)
            )),
        }
    }
    let mut out = String::from("<Placemark>");
    if let Some(name) = name {
        out.push_str(&format!("<name>{}</name>", escape(&name, tally)));
    }
    if let Some(description) = description {
        out.push_str(&format!(
            "<description>{}</description>",
            escape(&description, tally)
        ));
    }
    if let Some(stamp) = stamp {
        out.push_str(&format!(
            "<TimeStamp><when>{}</when></TimeStamp>",
            escape(&stamp, tally)
        ));
    } else if span.0.is_some() || span.1.is_some() {
        out.push_str("<TimeSpan>");
        if let Some(begin) = span.0 {
            out.push_str(&format!("<begin>{}</begin>", escape(&begin, tally)));
        }
        if let Some(end) = span.1 {
            out.push_str(&format!("<end>{}</end>", escape(&end, tally)));
        }
        out.push_str("</TimeSpan>");
    }
    if !extended.is_empty() {
        out.push_str(&format!("<ExtendedData>{extended}</ExtendedData>"));
    }
    if let Some(g) = &row.geometry {
        out.push_str(&geometry(g, tally));
    }
    out.push_str("</Placemark>");
    (folder, out)
}

pub(super) fn write_document<W: Write, F: FnMut(Progress)>(
    source: BatchSource,
    input: &Path,
    dest: Destination<'_>,
    out: &mut W,
    progress: &mut ProgressThrottle<F>,
    tally: &mut Tally,
    to: OutputFormat,
) -> Result<(), IqlebError> {
    let fail = io(dest);
    out.write_all(
        b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<kml xmlns=\"http://www.opengis.net/kml/2.2\">\n<Document>\n",
    )
    .map_err(&fail)?;
    let mut open: Vec<String> = Vec::new();
    let mut rendered = Tally::default();
    for_each_row(source, input, to, progress, tally, |row| {
        let (folder, text) = placemark(row, &mut rendered);
        let common = open.iter().zip(&folder).take_while(|(a, b)| a == b).count();
        while open.len() > common {
            open.pop();
            out.write_all(b"</Folder>\n").map_err(&fail)?;
        }
        for name in &folder[common..] {
            out.write_all(
                format!("<Folder><name>{}</name>\n", escape(name, &mut rendered)).as_bytes(),
            )
            .map_err(&fail)?;
            open.push(name.clone());
        }
        out.write_all(text.as_bytes()).map_err(&fail)?;
        out.write_all(b"\n").map_err(&fail)
    })?;
    for _ in &open {
        out.write_all(b"</Folder>\n").map_err(&fail)?;
    }
    out.write_all(b"</Document>\n</kml>\n").map_err(&fail)?;
    tally.dropped_m += rendered.dropped_m;
    tally.dropped_text += rendered.dropped_text;
    Ok(())
}

pub(super) const KMZ_DOCUMENT_BYTES: u64 = u32::MAX as u64 - 1;

struct Limited<W> {
    inner: W,
    room: u64,
    full: bool,
}

impl<W: Write> Write for Limited<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.full |= bytes.len() as u64 > self.room;
        if self.full {
            return Err(io::Error::other("the KMZ document is full"));
        }
        let written = self.inner.write(bytes)?;
        self.room -= written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

pub(super) fn write_kmz<F: FnMut(Progress)>(
    source: BatchSource,
    input: &Path,
    dest: Destination<'_>,
    out: BufWriter<File>,
    progress: &mut ProgressThrottle<F>,
    tally: &mut Tally,
    document_bytes: u64,
) -> Result<(), IqlebError> {
    let fail = io(dest);
    let mut zip = zip::ZipWriter::new(out.into_inner().map_err(|e| fail(e.into_error()))?);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .system(zip::System::Unix);
    zip.start_file("doc.kml", options)
        .map_err(|e| IqlebError::write_foreign(dest.display, e))?;
    let mut document = Limited {
        inner: &mut zip,
        room: document_bytes,
        full: false,
    };
    let mut buffered = BufWriter::new(&mut document);
    let written = write_document(
        source,
        input,
        dest,
        &mut buffered,
        progress,
        tally,
        OutputFormat::Kmz,
    )
    .and_then(|()| buffered.flush().map_err(&fail));
    drop(buffered);
    if document.full {
        return Err(refusal(
            input,
            OutputFormat::Kmz,
            "the KML inside the file would take 4 GiB or more; convert to KML instead",
        ));
    }
    written?;
    zip.finish()
        .map_err(|e| IqlebError::write_foreign(dest.display, e))?;
    Ok(())
}
