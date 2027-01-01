use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use serde_json::Value;

use super::typed::gpx_text;
use super::xml::{attribute, escape, number, text_of, ElementNames};
use super::{finish, for_each_row, io, refusal, Row, Tally};
use crate::claim::{open_for_write, staged_temp, StagedTemp};
use crate::format::OutputFormat;
use crate::progress::{Progress, ProgressThrottle};
use crate::read::geodata::model::{Geometry, Position};
use crate::read::BatchSource;
use crate::write::Destination;
use crate::IqlebError;

const POINT_ORDER: [&str; 17] = [
    "ele",
    "time",
    "magvar",
    "geoidheight",
    "name",
    "cmt",
    "desc",
    "src",
    "link",
    "sym",
    "type",
    "fix",
    "sat",
    "hdop",
    "vdop",
    "pdop",
    "ageofdgpsdata",
];

const LINE_ORDER: [&str; 7] = ["name", "cmt", "desc", "src", "link", "number", "type"];

const EXTENSION_NAMESPACE: &str = "https://github.com/Iqleb/Iqleb";

#[derive(Default)]
struct Later(Option<(BufWriter<File>, StagedTemp)>);

impl Later {
    fn add(&mut self, text: &str) -> Result<(), IqlebError> {
        if self.0.is_none() {
            let temp = staged_temp().map_err(unstaged)?;
            self.0 = Some((
                BufWriter::new(open_for_write(&temp).map_err(unstaged)?),
                temp,
            ));
        }
        self.0
            .as_mut()
            .map_or(Ok(()), |(held, _)| held.write_all(text.as_bytes()))
            .map_err(unstaged)
    }

    fn append_to(self, out: &mut BufWriter<File>, dest: Destination) -> Result<(), IqlebError> {
        let Some((mut held, temp)) = self.0 else {
            return Ok(());
        };
        held.flush().map_err(unstaged)?;
        let mut held = File::open(temp.path()).map_err(unstaged)?;
        std::io::copy(&mut held, out).map(drop).map_err(io(dest))
    }
}

fn unstaged(cause: std::io::Error) -> IqlebError {
    IqlebError::temp_unusable("the routes and tracks of the GPX file", cause)
}

type Cells = Vec<(String, Value)>;

fn take(cells: &mut Cells, name: &str) -> Option<String> {
    let at = cells.iter().position(|(column, _)| column == name)?;
    let text = gpx_text(name, &cells[at].1)?;
    cells.remove(at);
    Some(text)
}

fn alias(order: &[&str], cells: &mut Cells) {
    for (from, to) in [("description", "desc"), ("timestamp", "time")] {
        if order.contains(&to) && cells.iter().all(|(column, _)| column != to) {
            if let Some(cell) = cells
                .iter_mut()
                .find(|(column, value)| column == from && gpx_text(to, value).is_some())
            {
                cell.0 = to.to_owned();
            }
        }
    }
}

fn standard(order: &[&str], cells: &mut Cells, z: Option<f64>, tally: &mut Tally) -> String {
    let mut out = String::new();
    for name in order {
        let value = if *name == "ele" {
            match z {
                Some(z) => {
                    cells.retain(|(column, value)| {
                        column != "ele" || text_of(value).parse() != Ok(z)
                    });
                    Some(number(z))
                }
                None => take(cells, "ele"),
            }
        } else {
            take(cells, name)
        };
        let Some(value) = value else { continue };
        if *name == "link" {
            let text = take(cells, "link_text");
            out.push_str(&format!("<link href=\"{}\">", attribute(&value, tally)));
            if let Some(text) = text {
                out.push_str(&format!("<text>{}</text>", escape(&text, tally)));
            }
            out.push_str("</link>");
        } else {
            let tag = *name;
            out.push_str(&format!("<{tag}>{}</{tag}>", escape(&value, tally)));
        }
    }
    out
}

fn extensions(cells: &mut Cells, names: &mut ElementNames, tally: &mut Tally) -> String {
    if cells.is_empty() {
        return String::new();
    }
    let mut out = String::from("<extensions>");
    for (name, value) in cells.drain(..) {
        let tag = names.write(&name);
        out.push_str(&format!(
            "<{tag} xmlns=\"{EXTENSION_NAMESPACE}\">{}</{tag}>",
            escape(&text_of(&value), tally)
        ));
    }
    out.push_str("</extensions>");
    out
}

fn point(
    tag: &str,
    p: &Position,
    mut cells: Cells,
    names: &mut ElementNames,
    tally: &mut Tally,
    to: OutputFormat,
    display: &Path,
) -> Result<String, IqlebError> {
    if p.y.abs() > 90.0 || p.x.abs() > 180.0 {
        return Err(refusal(
            display,
            to,
            format!(
                "the position {} {} is outside WGS 84 degrees; GPX holds only latitude -90 to 90 and longitude -180 to 180",
                number(p.x),
                number(p.y)
            ),
        ));
    }
    if p.m.is_some() {
        tally.dropped_m += 1;
    }
    alias(&POINT_ORDER, &mut cells);
    let mut out = format!("<{tag} lat=\"{}\" lon=\"{}\">", number(p.y), number(p.x));
    out.push_str(&standard(&POINT_ORDER, &mut cells, p.z, tally));
    out.push_str(&extensions(&mut cells, names, tally));
    out.push_str(&format!("</{tag}>"));
    Ok(out)
}

fn line_points(
    tag: &str,
    list: &[Position],
    names: &mut ElementNames,
    tally: &mut Tally,
    to: OutputFormat,
    display: &Path,
) -> Result<String, IqlebError> {
    list.iter()
        .map(|p| point(tag, p, Vec::new(), names, tally, to, display))
        .collect::<Result<Vec<_>, _>>()
        .map(|points| points.concat())
}

pub(super) fn write<F: FnMut(Progress)>(
    source: BatchSource,
    input: &Path,
    dest: Destination<'_>,
    out: &mut BufWriter<File>,
    progress: &mut ProgressThrottle<F>,
    tally: &mut Tally,
) -> Result<(), IqlebError> {
    let fail = io(dest);
    let to = OutputFormat::Gpx;
    out.write_all(
        b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gpx version=\"1.1\" creator=\"Iqleb\" xmlns=\"http://www.topografix.com/GPX/1/1\">\n",
    )
    .map_err(&fail)?;
    let mut names = ElementNames::new(source.schema.fields().iter().map(|field| field.name()));
    let mut rendered = Tally::default();
    let mut open_track: Option<(String, Option<String>)> = None;
    let mut tracks_opened = 0u64;
    let mut segment_at = 0u64;
    let mut routes = Later::default();
    let mut tracks = Later::default();
    let mut dropped_rows = 0u64;
    for_each_row(source, input, to, progress, tally, |row: Row| {
        let Row {
            geometry,
            mut cells,
        } = row;
        let Some(geometry) = geometry.filter(|g| !g.is_empty()) else {
            dropped_rows += 1;
            return Ok(());
        };
        let is_track_point = matches!(geometry, Geometry::Point(_))
            && cells.iter().any(|(column, _)| column == "segment");
        let track_id = is_track_point.then(|| take(&mut cells, "track")).flatten();
        let segment = track_id
            .is_some()
            .then(|| take(&mut cells, "segment"))
            .flatten();
        match (&geometry, track_id) {
            (Geometry::Point(Some(p)), Some(track)) => {
                let mut text = String::new();
                let changed_track = open_track.as_ref().is_none_or(|(open, _)| *open != track);
                let changed_segment = open_track
                    .as_ref()
                    .is_none_or(|(_, open)| *open != segment);
                if changed_track {
                    if open_track.is_some() {
                        text.push_str("</trkseg></trk>\n");
                    }
                    text.push_str("<trk><trkseg>\n");
                    tracks_opened += 1;
                    segment_at = 0;
                } else if changed_segment {
                    text.push_str("</trkseg><trkseg>\n");
                    segment_at += 1;
                }
                rendered.renumbered += renumbered(&track, tracks_opened - 1)
                    + segment.as_deref().map_or(0, |value| renumbered(value, segment_at));
                open_track = Some((track, segment));
                text.push_str(&point("trkpt", p, cells, &mut names, &mut rendered, to, input)?);
                text.push('\n');
                tracks.add(&text)
            }
            (Geometry::Point(Some(p)), None) => {
                let mut text = point("wpt", p, cells, &mut names, &mut rendered, to, input)?;
                text.push('\n');
                out.write_all(text.as_bytes()).map_err(&fail)
            }
            (Geometry::LineString(list), _) => {
                alias(&LINE_ORDER, &mut cells);
                let mut text = String::from("<rte>");
                text.push_str(&standard(&LINE_ORDER, &mut cells, None, &mut rendered));
                text.push_str(&extensions(&mut cells, &mut names, &mut rendered));
                text.push_str(&line_points("rtept", list, &mut names, &mut rendered, to, input)?);
                text.push_str("</rte>\n");
                routes.add(&text)
            }
            (Geometry::MultiLineString(lines), _) => {
                let mut text = close(&mut open_track);
                alias(&LINE_ORDER, &mut cells);
                text.push_str("<trk>");
                tracks_opened += 1;
                text.push_str(&standard(&LINE_ORDER, &mut cells, None, &mut rendered));
                text.push_str(&extensions(&mut cells, &mut names, &mut rendered));
                for line in lines {
                    text.push_str("<trkseg>");
                    text.push_str(&line_points("trkpt", line, &mut names, &mut rendered, to, input)?);
                    text.push_str("</trkseg>");
                }
                text.push_str("</trk>\n");
                tracks.add(&text)
            }
            (other, _) => Err(refusal(
                input,
                to,
                format!(
                    "a {} feature cannot be written; GPX holds only points, lines and multi-part lines (waypoints, routes and tracks)",
                    other.name()
                ),
            )),
        }
    })?;
    if open_track.is_some() {
        tracks.add(&close(&mut open_track))?;
    }
    routes.append_to(out, dest)?;
    tracks.append_to(out, dest)?;
    out.write_all(b"</gpx>\n").map_err(&fail)?;
    tally.dropped_m += rendered.dropped_m;
    tally.dropped_text += rendered.dropped_text;
    tally.renumbered += rendered.renumbered;
    tally.dropped_rows += dropped_rows;
    tally.changed_names += names.written();
    finish(out, dest)
}

fn renumbered(value: &str, index: u64) -> u64 {
    u64::from(value.strip_suffix(".0").unwrap_or(value) != index.to_string())
}

fn close(open: &mut Option<(String, Option<String>)>) -> String {
    if open.take().is_some() {
        "</trkseg></trk>\n".to_owned()
    } else {
        String::new()
    }
}
