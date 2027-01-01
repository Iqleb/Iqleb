use super::model::{Geometry, Position, Vertices, MAX_GEOMETRY_DEPTH};
use super::table::{Cell, Table};
use super::xml::{check_root, Node};
use super::{Parsed, Report};

const DROPPED: [(&str, &str); 14] = [
    ("Style", "styles"),
    ("StyleMap", "styles"),
    ("GroundOverlay", "overlays"),
    ("ScreenOverlay", "overlays"),
    ("PhotoOverlay", "overlays"),
    ("Tour", "tours"),
    ("NetworkLink", "network links"),
    ("Region", "regions"),
    ("Model", "3D models"),
    ("address", "addresses"),
    ("AddressDetails", "addresses"),
    ("phoneNumber", "phone numbers"),
    ("Snippet", "snippets"),
    ("snippet", "snippets"),
];

pub(crate) fn parse(root: Node) -> Result<Parsed, String> {
    check_root(&root, "kml")?;
    let mut reader = Reader::default();
    for name in ["folder", "name", "description", "timestamp", "begin", "end"] {
        reader.table.column(name)?;
    }
    let mut path = Vec::new();
    reader.container(&root, &mut path)?;
    count_dropped(&root, &mut reader.report);
    Ok(Parsed::new(reader.table, reader.vertices, reader.report))
}

fn boundary_rings<'a>(polygon: &'a Node, boundary: &'a str) -> impl Iterator<Item = &'a Node> {
    polygon
        .children_named(boundary)
        .flat_map(|boundary| boundary.children_named("LinearRing"))
}

fn values_in(node: &Node) -> u64 {
    if node.children.is_empty() {
        let described =
            node.name != "SchemaData" && node.attrs.iter().any(|(name, _)| name != "name");
        u64::from(described || !node.text.trim().is_empty())
    } else {
        node.children
            .iter()
            .filter(|child| child.name != "displayName")
            .map(values_in)
            .sum()
    }
}

fn unread(node: &Node, column: &str) -> u64 {
    node.children
        .iter()
        .filter(|data| data.name != "SchemaData")
        .filter(|data| data.name != column || data.attr("name").is_none())
        .map(values_in)
        .sum()
}

fn values_without_column(node: &Node, child: &Node) -> Option<(&'static str, u64)> {
    match (node.name.as_str(), child.name.as_str()) {
        ("Placemark", "ExtendedData") => {
            let schemas = child.children_named("SchemaData");
            let count =
                unread(child, "Data") + schemas.map(|s| unread(s, "SimpleData")).sum::<u64>();
            Some(("custom data values", count))
        }
        ("Track" | "MultiTrack", "ExtendedData") => Some(("track data values", values_in(child))),
        (_, "ExtendedData") => Some(("data values outside placemarks", values_in(child))),
        ("Track", "angles") => Some(("track angles", values_in(child))),
        (_, "author") => Some(("authors", 1)),
        (_, "link") => Some(("links", 1)),
        _ => None,
    }
}

fn count_dropped(node: &Node, report: &mut Report) {
    for child in &node.children {
        if let Some((label, count)) = values_without_column(node, child) {
            report.count_dropped_by(label, count);
            continue;
        }
        let empty = child.children.is_empty() && child.text.trim().is_empty();
        if child.name == "description"
            && matches!(node.name.as_str(), "Document" | "Folder")
            && !empty
        {
            report.count_dropped_by("folder and document descriptions", 1);
        }
        if let Some((_, label)) = DROPPED.iter().find(|(name, _)| *name == child.name) {
            if !(empty && matches!(*label, "addresses" | "phone numbers" | "snippets")) {
                report.count_dropped_by(label, 1);
            }
        }
        count_dropped(child, report);
    }
}

pub(super) fn repeated_folder_bytes(node: &Node, path_bytes: u64) -> u64 {
    node.children
        .iter()
        .map(|child| match child.name.as_str() {
            "Placemark" => path_bytes,
            "Document" | "Folder" => {
                let name = child
                    .child_text("name")
                    .map_or(0, |name| name.len() as u64 + 1);
                repeated_folder_bytes(child, path_bytes.saturating_add(name))
            }
            "kml" => repeated_folder_bytes(child, path_bytes),
            _ => 0,
        })
        .fold(0, u64::saturating_add)
}

#[derive(Default)]
struct Reader {
    table: Table,
    vertices: Vertices,
    report: Report,
}

impl Reader {
    fn container(&mut self, node: &Node, path: &mut Vec<String>) -> Result<(), String> {
        for child in &node.children {
            match child.name.as_str() {
                "Placemark" => self.placemark(child, path)?,
                "Document" | "Folder" => {
                    path.push(child.child_text("name").unwrap_or("").to_owned());
                    self.container(child, path)?;
                    path.pop();
                }
                "kml" => self.container(child, path)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn placemark(&mut self, node: &Node, path: &[String]) -> Result<(), String> {
        let mut cells = Vec::new();
        let folder: Vec<&str> = path
            .iter()
            .map(String::as_str)
            .filter(|s| !s.is_empty())
            .collect();
        if !folder.is_empty() {
            cells.push((self.table.column("folder")?, Cell::Text(folder.join("/"))));
        }
        for tag in ["name", "description"] {
            if let Some(text) = node.child_value(tag) {
                cells.push((self.table.column(tag)?, Cell::Text(text.to_owned())));
            }
        }
        if let Some(stamp) = node.child("TimeStamp").and_then(|t| t.child_text("when")) {
            cells.push((
                self.table.column("timestamp")?,
                Cell::Text(stamp.to_owned()),
            ));
        }
        if let Some(span) = node.child("TimeSpan") {
            for tag in ["begin", "end"] {
                if let Some(text) = span.child_text(tag) {
                    cells.push((self.table.column(tag)?, Cell::Text(text.to_owned())));
                }
            }
        }
        for extended in node.children_named("ExtendedData") {
            self.extended(extended, &mut cells)?;
        }
        let mut geometries = Vec::new();
        for child in &node.children {
            if let Some(geometry) = self.geometry(child, 0)? {
                geometries.push(geometry);
            }
        }
        let mut geometry = match geometries.len() {
            0 => {
                self.report.null_geometries += 1;
                None
            }
            1 => geometries.pop(),
            _ => Some(Geometry::Collection(geometries)),
        };
        if let Some(geometry) = &mut geometry {
            self.report.note_dropped(geometry.normalize());
        }
        self.table.push_xml(geometry.map(|g| g.to_wkt()), cells)
    }

    fn extended(&mut self, node: &Node, cells: &mut Vec<(usize, Cell)>) -> Result<(), String> {
        for data in node.children_named("Data") {
            if let Some(name) = data.attr("name") {
                if let Some(value) = data.child_value("value") {
                    cells.push((self.table.column(name)?, Cell::Text(value.to_owned())));
                }
            }
        }
        for schema in node.children_named("SchemaData") {
            for data in schema.children_named("SimpleData") {
                if let Some(name) = data.attr("name") {
                    cells.push((self.table.column(name)?, Cell::Text(data.text.clone())));
                }
            }
        }
        Ok(())
    }

    fn geometry(&mut self, node: &Node, depth: usize) -> Result<Option<Geometry>, String> {
        if depth > MAX_GEOMETRY_DEPTH {
            return Err(format!(
                "geometries nested deeper than {MAX_GEOMETRY_DEPTH} levels"
            ));
        }
        Ok(Some(match node.name.as_str() {
            "Point" => match self.coordinate_list(node) {
                Some(text) => {
                    let mut positions = self.coordinates(text)?;
                    if positions.len() != 1 {
                        return Err("a Point has more than one coordinate tuple".to_owned());
                    }
                    Geometry::Point(positions.pop())
                }
                None => Geometry::Point(None),
            },
            "LineString" | "LinearRing" => Geometry::LineString(self.line(node)?),
            "Polygon" => {
                let mut rings = Vec::new();
                let mut outer = boundary_rings(node, "outerBoundaryIs");
                if let Some(ring) = outer.next() {
                    rings.push(self.line(ring)?);
                }
                let further = outer.filter(|ring| ring.child_text("coordinates").is_some());
                self.report
                    .count_dropped_by("further outer rings", further.count() as u64);
                for ring in boundary_rings(node, "innerBoundaryIs") {
                    rings.push(self.line(ring)?);
                }
                Geometry::Polygon(rings)
            }
            "MultiGeometry" => {
                let mut parts = Vec::new();
                for child in &node.children {
                    if let Some(part) = self.geometry(child, depth + 1)? {
                        parts.push(part);
                    }
                }
                Geometry::Collection(parts)
            }
            "Track" => Geometry::LineString(self.track(node)?),
            "MultiTrack" => {
                let mut lines = Vec::new();
                for track in node.children_named("Track") {
                    lines.push(self.track(track)?);
                }
                Geometry::MultiLineString(lines)
            }
            _ => return Ok(None),
        }))
    }

    fn line(&mut self, node: &Node) -> Result<Vec<Position>, String> {
        match self.coordinate_list(node) {
            Some(text) => self.coordinates(text),
            None => Ok(Vec::new()),
        }
    }

    fn coordinate_list<'a>(&mut self, node: &'a Node) -> Option<&'a str> {
        let further = node.children_named("coordinates").skip(1);
        self.report.count_dropped_by(
            "further coordinate lists",
            further.filter(|list| !list.text.trim().is_empty()).count() as u64,
        );
        node.child_text("coordinates")
    }

    fn track(&mut self, node: &Node) -> Result<Vec<Position>, String> {
        let mut positions = Vec::new();
        for coord in node.children_named("coord") {
            let numbers = coord
                .text
                .split_whitespace()
                .map(parse_number)
                .collect::<Result<Vec<_>, _>>()?;
            if numbers.is_empty() {
                continue;
            }
            if !(2..=3).contains(&numbers.len()) {
                return Err(format!(
                    "a gx:coord holds {} values; it holds two or three",
                    numbers.len()
                ));
            }
            self.vertices.add(1)?;
            positions.push(Position {
                x: numbers[0],
                y: numbers[1],
                z: numbers.get(2).copied(),
                m: None,
            });
        }
        let whens = node.children_named("when").count() as u64;
        self.report.count_dropped_by("track timestamps", whens);
        Ok(positions)
    }

    fn coordinates(&mut self, text: &str) -> Result<Vec<Position>, String> {
        let mut positions = Vec::new();
        for tuple in text.split_whitespace() {
            let numbers = tuple
                .split(',')
                .map(parse_number)
                .collect::<Result<Vec<_>, _>>()?;
            if !(2..=3).contains(&numbers.len()) {
                return Err(format!(
                    "the coordinate tuple '{tuple}' holds {} values; it holds two or three",
                    numbers.len()
                ));
            }
            positions.push(Position {
                x: numbers[0],
                y: numbers[1],
                z: numbers.get(2).copied(),
                m: None,
            });
        }
        self.vertices.add(positions.len())?;
        Ok(positions)
    }
}

fn parse_number(text: &str) -> Result<f64, String> {
    match text.trim().parse::<f64>() {
        Ok(value) if value.is_finite() => Ok(value),
        _ => Err(format!("'{text}' is not a finite number")),
    }
}
