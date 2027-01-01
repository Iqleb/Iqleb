mod tree;

use std::collections::HashSet;

use super::model::{Geometry, Position, Vertices, MAX_GEOMETRY_DEPTH};
use super::table::{Cell, Table};
use super::{Parsed, Report, GEOMETRY_COLUMN};
use crate::detail::{Detail, Ours};
use crate::read::json::tree::{is_integer_literal, underflows_to_zero, Json, Record};

pub(crate) const MAX_FEATURES: usize = 20_000_000;

const FEATURE_MEMBERS: [&str; 6] = ["type", "id", "bbox", "crs", "geometry", "properties"];
const COLLECTION_MEMBERS: [&str; 5] = ["type", "bbox", "crs", "features", "name"];
const GEOMETRY_MEMBERS: [&str; 5] = ["type", "bbox", "crs", "coordinates", "geometries"];

const CRS84_URNS: [&str; 2] = [
    "urn:ogc:def:crs:OGC:1.3:CRS84",
    "urn:ogc:def:crs:OGC::CRS84",
];

pub(crate) fn parse(bytes: &[u8]) -> Result<Parsed, Detail> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let root = tree::parse(bytes).map_err(|e| {
        let text = e.to_string();
        let (line, col) = (e.line().max(1), e.column().max(1));
        if text.starts_with("duplicate key") {
            let sentence = text.rfind(" at line ").map_or(&*text, |at| &text[..at]);
            Detail::json_refused(format!("{sentence} at line {line}, col {col}"))
        } else if text.contains("recursion limit") {
            Detail::json_refused("the JSON is nested more than 128 levels deep")
        } else {
            Detail::ours(Ours::JsonDamaged { line, col })
        }
    })?;
    build(root).map_err(Detail::json_refused)
}

fn build(root: Json) -> Result<Parsed, String> {
    let Json::Object(root) = root else {
        return Err("the top-level value is not a GeoJSON object".to_owned());
    };
    let mut reader = Reader::default();
    match type_of(&root)? {
        "FeatureCollection" => {
            check_crs(&root)?;
            let named = member(&root, "name").is_some();
            reader
                .report
                .count_ignored("collection name", u64::from(named));
            let features = member(&root, "features")
                .and_then(items)
                .ok_or("the FeatureCollection has no 'features' array")?;
            if features.len() > MAX_FEATURES {
                return Err(format!("more than {MAX_FEATURES} features"));
            }
            reader.report.count_dropped_by(
                "collection members outside 'features'",
                foreign_members(&root, &COLLECTION_MEMBERS),
            );
            reader.id_name = feature_id_name(features.iter().filter_map(object));
            for feature in features {
                let Json::Object(feature) = feature else {
                    return Err("a member of 'features' is not an object".to_owned());
                };
                reader.feature(feature)?;
            }
        }
        "Feature" => {
            reader.id_name = feature_id_name(std::iter::once(&root));
            reader.feature(&root)?;
        }
        _ => reader.bare(&Json::Object(root))?,
    }
    Ok(Parsed::new(reader.table, reader.vertices, reader.report))
}

fn foreign_members(object: &Record, known: &[&str]) -> u64 {
    object
        .iter()
        .filter(|(key, _)| !known.contains(&key.as_str()))
        .count() as u64
}

fn member<'a>(object: &'a Record, name: &str) -> Option<&'a Json> {
    object
        .iter()
        .find_map(|(key, value)| (key == name).then_some(value))
}

fn object(value: &Json) -> Option<&Record> {
    match value {
        Json::Object(members) => Some(members),
        _ => None,
    }
}

fn items(value: &Json) -> Option<&Vec<Json>> {
    match value {
        Json::Array(items) => Some(items),
        _ => None,
    }
}

fn string(value: &Json) -> Option<&str> {
    match value {
        Json::Str(text) => Some(text),
        _ => None,
    }
}

fn feature_id_name<'a>(features: impl Iterator<Item = &'a Record> + Clone) -> String {
    let properties = features
        .filter_map(|feature| member(feature, "properties").and_then(object))
        .flatten();
    if !properties
        .clone()
        .any(|(key, value)| key == "id" && *value != Json::Null)
    {
        return "id".to_owned();
    }
    let mut name = "feature_id".to_owned();
    let taken: HashSet<&str> = properties
        .map(|(key, _)| key.as_str())
        .filter(|key| key.starts_with("feature_id"))
        .collect();
    while taken.contains(name.as_str()) {
        name.push('_');
    }
    name
}

fn type_of(object: &Record) -> Result<&str, String> {
    member(object, "type")
        .and_then(string)
        .ok_or_else(|| "an object has no 'type' member".to_owned())
}

fn check_crs(holder: &Record) -> Result<(), String> {
    let Some(crs) = member(holder, "crs").filter(|crs| **crs != Json::Null) else {
        return Ok(());
    };
    let name = object(crs)
        .and_then(|crs| member(crs, "properties"))
        .and_then(object)
        .and_then(|properties| member(properties, "name"))
        .and_then(string)
        .map(str::to_owned)
        .unwrap_or_else(|| crs.to_string());
    if CRS84_URNS.contains(&name.as_str()) {
        Ok(())
    } else {
        Err(format!(
            "the file declares the coordinate system {name}; Iqleb never reprojects, and GeoJSON holds only WGS 84 longitude and latitude"
        ))
    }
}

#[derive(Default)]
struct Reader {
    table: Table,
    vertices: Vertices,
    report: Report,
    id_name: String,
}

impl Reader {
    fn bare(&mut self, value: &Json) -> Result<(), String> {
        let geometry = self.geometry(value, 0)?;
        let wkt = self.text_of(geometry);
        self.table.push(wkt, Vec::new())
    }

    fn text_of(&mut self, geometry: Option<Geometry>) -> Option<String> {
        geometry.map(|mut g| {
            self.report.note_dropped(g.normalize());
            g.to_wkt()
        })
    }

    fn feature(&mut self, feature: &Record) -> Result<(), String> {
        if type_of(feature)? != "Feature" {
            return Err("a member of 'features' does not have the type Feature".to_owned());
        }
        check_crs(feature)?;
        let geometry = match member(feature, "geometry") {
            None | Some(Json::Null) => {
                self.report.null_geometries += 1;
                None
            }
            Some(value) => {
                let geometry = self.geometry(value, 0)?;
                self.text_of(geometry)
            }
        };
        self.report.count_dropped_by(
            "feature members outside 'properties'",
            foreign_members(feature, &FEATURE_MEMBERS),
        );
        let mut cells = Vec::new();
        match member(feature, "id") {
            None | Some(Json::Null) => {}
            Some(id) => {
                let column = self.table.column(&self.id_name)?;
                self.table.feature_id = Some(column);
                cells.push((column, property(id)));
            }
        }
        match member(feature, "properties") {
            None | Some(Json::Null) => {}
            Some(Json::Object(properties)) => {
                for (key, value) in properties {
                    if *value == Json::Null {
                        if key != GEOMETRY_COLUMN {
                            self.table.null(key)?;
                        }
                        continue;
                    }
                    let column = self.table.column(key)?;
                    cells.push((column, property(value)));
                }
            }
            Some(_) => return Err("a feature's 'properties' is not an object".to_owned()),
        }
        self.table.push(geometry, cells)
    }

    fn geometry(&mut self, value: &Json, depth: usize) -> Result<Option<Geometry>, String> {
        if *value == Json::Null {
            return Ok(None);
        }
        if depth > MAX_GEOMETRY_DEPTH {
            return Err(format!(
                "geometries nested deeper than {MAX_GEOMETRY_DEPTH} levels"
            ));
        }
        let Json::Object(object) = value else {
            return Err("a geometry is not an object".to_owned());
        };
        check_crs(object)?;
        self.report.count_dropped_by(
            "geometry members outside 'coordinates'",
            foreign_members(object, &GEOMETRY_MEMBERS),
        );
        let name = type_of(object)?;
        if name == "GeometryCollection" {
            let members = member(object, "geometries")
                .and_then(items)
                .ok_or("a GeometryCollection has no 'geometries' array")?;
            let mut parts = Vec::new();
            for member in members {
                match self.geometry(member, depth + 1)? {
                    Some(part) => parts.push(part),
                    None => return Err("a GeometryCollection holds a null member".to_owned()),
                }
            }
            return Ok(Some(Geometry::Collection(parts)));
        }
        let coordinates = member(object, "coordinates")
            .ok_or_else(|| format!("a {name} geometry has no 'coordinates'"))?;
        let geometry = match name {
            "Point" => {
                let array = array_of(coordinates)?;
                if array.is_empty() {
                    Geometry::Point(None)
                } else {
                    Geometry::Point(Some(self.position(coordinates)?))
                }
            }
            "LineString" => Geometry::LineString(self.positions(coordinates)?),
            "Polygon" => Geometry::Polygon(self.rings(coordinates)?),
            "MultiPoint" => Geometry::MultiPoint(self.positions(coordinates)?),
            "MultiLineString" => Geometry::MultiLineString(self.rings(coordinates)?),
            "MultiPolygon" => Geometry::MultiPolygon(
                array_of(coordinates)?
                    .iter()
                    .map(|polygon| self.rings(polygon))
                    .collect::<Result<_, _>>()?,
            ),
            other => return Err(format!("the geometry type {other} is not a GeoJSON type")),
        };
        Ok(Some(geometry))
    }

    fn position(&mut self, value: &Json) -> Result<Position, String> {
        let array = array_of(value)?;
        if array.len() < 2 || array.len() > 4 {
            return Err(format!(
                "a position has {} elements; GeoJSON positions have two to four",
                array.len()
            ));
        }
        let mut numbers = [0.0f64; 4];
        for (slot, item) in numbers.iter_mut().zip(array) {
            *slot = item
                .as_f64()
                .filter(|n| n.is_finite())
                .ok_or("a position holds a value that is not a finite number")?;
        }
        self.vertices.add(1)?;
        Ok(Position {
            x: numbers[0],
            y: numbers[1],
            z: (array.len() >= 3).then_some(numbers[2]),
            m: (array.len() == 4).then_some(numbers[3]),
        })
    }

    fn positions(&mut self, value: &Json) -> Result<Vec<Position>, String> {
        array_of(value)?
            .iter()
            .map(|item| self.position(item))
            .collect()
    }

    fn rings(&mut self, value: &Json) -> Result<Vec<Vec<Position>>, String> {
        array_of(value)?
            .iter()
            .map(|item| self.positions(item))
            .collect()
    }
}

fn array_of(value: &Json) -> Result<&Vec<Json>, String> {
    items(value).ok_or_else(|| "a coordinates member is not an array".to_owned())
}

fn property(value: &Json) -> Cell {
    match value {
        Json::Bool(b) => Cell::Bool(*b),
        Json::Int(i) => Cell::Int(*i),
        Json::Num(literal) if is_integer_literal(literal) || underflows_to_zero(literal) => {
            Cell::Text(literal.to_string())
        }
        Json::Num(_) => value
            .as_f64()
            .map_or_else(|| Cell::Text(value.to_string()), Cell::Float),
        other => Cell::Text(other.text_form()),
    }
}
