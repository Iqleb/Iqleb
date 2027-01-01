use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use serde_json::{json, Map, Number, Value};

use super::{finish, for_each_row, io, Row, Tally};
use crate::progress::{Progress, ProgressThrottle};
use crate::read::geodata::model::{Geometry, Position};
use crate::read::geodata::FEATURE_ID_KEY;
use crate::read::BatchSource;
use crate::write::Destination;
use crate::IqlebError;

fn number(value: f64) -> Value {
    Number::from_f64(value).map_or(Value::Null, Value::Number)
}

fn position(p: &Position, tally: &mut Tally) -> Value {
    let mut out = vec![number(p.x), number(p.y)];
    if let Some(z) = p.z {
        out.push(number(z));
    }
    if p.m.is_some() {
        tally.dropped_m += 1;
    }
    Value::Array(out)
}

fn positions(list: &[Position], tally: &mut Tally) -> Value {
    Value::Array(list.iter().map(|p| position(p, tally)).collect())
}

fn rings(list: &[Vec<Position>], tally: &mut Tally) -> Value {
    Value::Array(list.iter().map(|r| positions(r, tally)).collect())
}

fn geometry(g: &Geometry, tally: &mut Tally) -> Value {
    let name = match g {
        Geometry::Point(_) => "Point",
        Geometry::LineString(_) => "LineString",
        Geometry::Polygon(_) => "Polygon",
        Geometry::MultiPoint(_) => "MultiPoint",
        Geometry::MultiLineString(_) => "MultiLineString",
        Geometry::MultiPolygon(_) => "MultiPolygon",
        Geometry::Collection(_) => "GeometryCollection",
    };
    if let Geometry::Collection(parts) = g {
        let parts: Vec<Value> = parts.iter().map(|part| geometry(part, tally)).collect();
        return json!({"type": name, "geometries": parts});
    }
    let coordinates = match g {
        Geometry::Point(None) => Value::Array(Vec::new()),
        Geometry::Point(Some(p)) => position(p, tally),
        Geometry::LineString(l) | Geometry::MultiPoint(l) => positions(l, tally),
        Geometry::Polygon(r) | Geometry::MultiLineString(r) => rings(r, tally),
        Geometry::MultiPolygon(p) => Value::Array(p.iter().map(|rs| rings(rs, tally)).collect()),
        Geometry::Collection(_) => Value::Null,
    };
    json!({"type": name, "coordinates": coordinates})
}

fn feature(row: Row, id: Option<&str>, tally: &mut Tally) -> Value {
    let mut object = Map::new();
    object.insert("type".to_owned(), Value::String("Feature".to_owned()));
    let mut properties = Map::new();
    for (name, value) in row.cells {
        let is_feature_id = id == Some(name.as_str());
        match value {
            Value::Null if is_feature_id => {}
            Value::String(_) | Value::Number(_) if is_feature_id => {
                object.insert("id".to_owned(), value);
            }
            _ => {
                properties.insert(name, value);
            }
        }
    }
    object.insert(
        "geometry".to_owned(),
        row.geometry.map_or(Value::Null, |g| geometry(&g, tally)),
    );
    object.insert("properties".to_owned(), Value::Object(properties));
    Value::Object(object)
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
    out.write_all(b"{\"type\":\"FeatureCollection\",\"features\":[")
        .map_err(&fail)?;
    let id = source
        .schema
        .fields()
        .iter()
        .find(|field| field.metadata().contains_key(FEATURE_ID_KEY))
        .map(|field| field.name().clone());
    let mut first = true;
    let mut dropped = Tally::default();
    for_each_row(
        source,
        input,
        crate::format::OutputFormat::Geojson,
        progress,
        tally,
        |row| {
            let value = feature(row, id.as_deref(), &mut dropped);
            out.write_all(if first { b"\n" } else { b",\n" })
                .map_err(&fail)?;
            first = false;
            serde_json::to_writer(&mut *out, &value)
                .map_err(|e| IqlebError::write_foreign(dest.display, e))
        },
    )?;
    tally.dropped_m += dropped.dropped_m;
    out.write_all(if first { b"]}\n" } else { b"\n]}\n" })
        .map_err(&fail)?;
    finish(out, dest)
}
