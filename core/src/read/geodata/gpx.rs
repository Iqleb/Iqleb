use super::model::{Geometry, Position, Vertices};
use super::table::{Cell, Table};
use super::xml::{check_root, Node};
use super::{Parsed, Report};

pub(crate) const TRACK_POINTS: &str = "track_points";

pub(crate) const TRACKS: &str = "tracks";

pub(crate) const TABLES: [&str; 4] = ["waypoints", "routes", TRACKS, TRACK_POINTS];

const IDENTITY: [&str; 8] = [
    "name",
    "cmt",
    "desc",
    "src",
    "link",
    "link_text",
    "number",
    "type",
];

const POINT_FIELDS: [&str; 17] = [
    "name",
    "cmt",
    "desc",
    "src",
    "link",
    "link_text",
    "sym",
    "type",
    "ele",
    "time",
    "magvar",
    "geoidheight",
    "fix",
    "sat",
    "hdop",
    "vdop",
    "pdop",
];

const POINT_TAIL: [&str; 4] = ["ageofdgpsdata", "dgpsid", "speed", "course"];

const FLOATS: [&str; 9] = [
    "ele",
    "magvar",
    "geoidheight",
    "hdop",
    "vdop",
    "pdop",
    "ageofdgpsdata",
    "speed",
    "course",
];

const FREE_TEXT: [&str; 7] = ["name", "cmt", "desc", "src", "link_text", "sym", "type"];

const INTEGERS: [&str; 3] = ["sat", "dgpsid", "number"];

const LINE_PARTS: [&str; 2] = ["trkseg", "rtept"];

const ROWS: [&str; 3] = ["wpt", "rte", "trk"];

const WRITTEN_BY_DEFAULT: [&str; 2] = ["bounds", "time"];

pub(crate) struct Document {
    root: Node,
}

pub(crate) fn read(root: Node) -> Result<Document, String> {
    check_root(&root, "gpx")?;
    Ok(Document { root })
}

impl Document {
    pub(crate) fn tables(&self) -> Vec<&'static str> {
        let has_points = self.root.children_named("trk").any(|trk| {
            trk.children_named("trkseg")
                .any(|s| s.child("trkpt").is_some())
        });
        TABLES
            .into_iter()
            .filter(|table| match *table {
                "waypoints" => self.root.child("wpt").is_some(),
                "routes" => self.root.child("rte").is_some(),
                TRACKS => self.root.child("trk").is_some(),
                _ => has_points,
            })
            .collect()
    }

    pub(crate) fn track_point_values(&self) -> u64 {
        self.root
            .children_named("trk")
            .flat_map(|trk| trk.children_named("trkseg"))
            .flat_map(|segment| segment.children_named("trkpt"))
            .map(lost_values)
            .sum()
    }

    fn file_values(&self) -> u64 {
        self.root
            .children
            .iter()
            .filter(|child| !ROWS.contains(&child.name.as_str()))
            .flat_map(|child| match child.name.as_str() {
                "metadata" => child.children.as_slice(),
                _ => std::slice::from_ref(child),
            })
            .filter(|child| !WRITTEN_BY_DEFAULT.contains(&child.name.as_str()))
            .map(values_in)
            .sum()
    }

    pub(crate) fn table(&self, name: &str) -> Result<Parsed, String> {
        let mut reader = Reader::default();
        match name {
            "waypoints" => {
                reader.register(&POINT_FIELDS, &POINT_TAIL)?;
                for wpt in self.root.children_named("wpt") {
                    reader.point_row(wpt, &[])?;
                }
            }
            "routes" => {
                reader.register(&IDENTITY, &[])?;
                for rte in self.root.children_named("rte") {
                    reader.line_row(rte, false)?;
                }
            }
            TRACKS => {
                reader.register(&IDENTITY, &[])?;
                for trk in self.root.children_named("trk") {
                    reader.line_row(trk, true)?;
                }
            }
            _ => {
                reader.register(&["track", "segment"], &[])?;
                reader.register(&POINT_FIELDS, &POINT_TAIL)?;
                for (track, trk) in self.root.children_named("trk").enumerate() {
                    for (segment, seg) in trk.children_named("trkseg").enumerate() {
                        reader.count_segment(seg);
                        let prefix = [
                            ("track", Cell::Int(track as i64)),
                            ("segment", Cell::Int(segment as i64)),
                        ];
                        for point in seg.children_named("trkpt") {
                            reader.point_row(point, &prefix)?;
                        }
                    }
                }
            }
        }
        reader
            .report
            .count_dropped_by("values of the file itself", self.file_values());
        Ok(Parsed::new(reader.table, reader.vertices, reader.report))
    }
}

#[derive(Default)]
struct Reader {
    table: Table,
    vertices: Vertices,
    report: Report,
}

fn coordinate(point: &Node, key: &str, limit: f64) -> Result<f64, String> {
    let text = point
        .attr(key)
        .ok_or_else(|| format!("a <{}> element has no {key} attribute", point.name))?;
    match text.trim().parse::<f64>() {
        Ok(value) if value.is_finite() && value.abs() <= limit => Ok(value),
        _ => Err(format!(
            "a <{}> element has {key} '{text}', outside WGS 84 degrees (±{limit})",
            point.name
        )),
    }
}

fn float_of(node: &Node, name: &str) -> Option<f64> {
    node.child_text(name)?
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

fn leaves<'a>(node: &'a Node, out: &mut Vec<(&'a str, &'a str)>) {
    for child in &node.children {
        if child.children.is_empty() {
            if child.attrs.is_empty() || !child.text.trim().is_empty() {
                out.push((child.name.as_str(), child.text.as_str()));
            }
        } else {
            leaves(child, out);
        }
    }
}

fn values_in(node: &Node) -> u64 {
    let attributes = node
        .attrs
        .iter()
        .filter(|(name, value)| !value.is_empty() && !(name == "lon" && node.attr("lat").is_some()))
        .count() as u64;
    attributes + u64::from(!node.text.trim().is_empty()) + values_below(node)
}

fn values_below(node: &Node) -> u64 {
    node.children.iter().map(values_in).sum()
}

fn lost_values(point: &Node) -> u64 {
    values_below(point) - u64::from(float_of(point, "ele").is_some())
}

impl Reader {
    fn register(&mut self, first: &[&str], second: &[&str]) -> Result<(), String> {
        for name in first.iter().chain(second) {
            self.table.column(name)?;
        }
        Ok(())
    }

    fn position(&mut self, point: &Node) -> Result<Position, String> {
        let y = coordinate(point, "lat", 90.0)?;
        let x = coordinate(point, "lon", 180.0)?;
        self.vertices.add(1)?;
        Ok(Position {
            x,
            y,
            z: float_of(point, "ele"),
            m: None,
        })
    }

    fn cells(
        &mut self,
        node: &Node,
        prefix: &[(&str, Cell)],
    ) -> Result<Vec<(usize, Cell)>, String> {
        let mut cells = Vec::new();
        for (name, cell) in prefix {
            cells.push((self.table.column(name)?, cell.clone()));
        }
        for child in &node.children {
            let name = child.name.as_str();
            if name == "extensions" {
                continue;
            }
            let value = if name == "link" {
                let href = child.attr("href").unwrap_or("");
                if let Some(text) = child.child_value("text") {
                    cells.push((self.table.column("link_text")?, Cell::Text(text.to_owned())));
                }
                href.to_owned()
            } else if child.children.is_empty() {
                child.text.clone()
            } else {
                continue;
            };
            let name = match name {
                "url" => "link",
                "urlname" => "link_text",
                other => other,
            };
            if !self.known(name) {
                continue;
            }
            let free = FREE_TEXT.contains(&name);
            let value = if free { &value } else { value.trim() };
            if value.is_empty() && !free {
                continue;
            }
            cells.push((self.table.column(name)?, typed(name, value)));
        }
        for extension in node.children_named("extensions") {
            let mut found = Vec::new();
            leaves(extension, &mut found);
            for (name, value) in found {
                cells.push((self.table.column(name)?, Cell::Text(value.to_owned())));
            }
        }
        let held = cells[prefix.len()..]
            .iter()
            .filter(|(_, cell)| !matches!(cell, Cell::Text(text) if text.trim().is_empty()))
            .count() as u64;
        let values: u64 = node
            .children
            .iter()
            .filter(|child| !LINE_PARTS.contains(&child.name.as_str()))
            .map(values_in)
            .sum();
        self.report
            .count_dropped_by("values without a column", values - held);
        Ok(cells)
    }

    fn known(&self, name: &str) -> bool {
        IDENTITY.contains(&name) || POINT_FIELDS.contains(&name) || POINT_TAIL.contains(&name)
    }

    fn point_row(&mut self, point: &Node, prefix: &[(&str, Cell)]) -> Result<(), String> {
        let position = self.position(point)?;
        let cells = self.cells(point, prefix)?;
        self.table
            .push_xml(Some(Geometry::Point(Some(position)).to_wkt()), cells)
    }

    fn line_row(&mut self, parent: &Node, segmented: bool) -> Result<(), String> {
        let cells = self.cells(parent, &[])?;
        let mut geometry = if segmented {
            let mut lines = Vec::new();
            for segment in parent.children_named("trkseg") {
                self.count_segment(segment);
                lines.push(self.line(segment, "trkpt")?);
            }
            Geometry::MultiLineString(lines)
        } else {
            let line = self.line(parent, "rtept")?;
            let lost = parent.children_named("rtept").map(lost_values).sum();
            self.report.count_dropped_by("route point values", lost);
            Geometry::LineString(line)
        };
        self.report.note_dropped(geometry.normalize());
        self.table.push_xml(Some(geometry.to_wkt()), cells)
    }

    fn count_segment(&mut self, segment: &Node) {
        let values = segment
            .children
            .iter()
            .filter(|child| child.name != "trkpt")
            .map(values_in)
            .sum();
        self.report
            .count_dropped_by("values without a column", values);
    }

    fn line(&mut self, parent: &Node, point_tag: &str) -> Result<Vec<Position>, String> {
        parent
            .children_named(point_tag)
            .map(|point| self.position(point))
            .collect()
    }
}

fn typed(name: &str, value: &str) -> Cell {
    if FLOATS.contains(&name) {
        if let Ok(parsed) = value.parse::<f64>() {
            if parsed.is_finite() {
                return Cell::Float(parsed);
            }
        }
    } else if INTEGERS.contains(&name) {
        if let Ok(parsed) = value.parse::<i64>() {
            return Cell::Int(parsed);
        }
    }
    Cell::Text(value.to_owned())
}
