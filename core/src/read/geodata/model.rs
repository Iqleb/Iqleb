use std::fmt::Write;

pub(crate) const MAX_GEOMETRY_DEPTH: usize = 16;
pub(crate) const MAX_VERTICES: u64 = 100_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Position {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) z: Option<f64>,
    pub(crate) m: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Geometry {
    Point(Option<Position>),
    LineString(Vec<Position>),
    Polygon(Vec<Vec<Position>>),
    MultiPoint(Vec<Position>),
    MultiLineString(Vec<Vec<Position>>),
    MultiPolygon(Vec<Vec<Vec<Position>>>),
    Collection(Vec<Geometry>),
}

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Dropped {
    pub(crate) z: u64,
    pub(crate) m: u64,
}

impl Dropped {
    pub(crate) fn add(&mut self, other: Dropped) {
        self.z += other.z;
        self.m += other.m;
    }
}

#[derive(Debug, Default)]
pub(crate) struct Vertices {
    pub(crate) count: u64,
}

impl Vertices {
    pub(crate) fn add(&mut self, n: usize) -> Result<(), String> {
        self.count = self.count.saturating_add(n as u64);
        if self.count > MAX_VERTICES {
            return Err(format!(
                "more than {MAX_VERTICES} vertices; the limit protects memory"
            ));
        }
        Ok(())
    }
}

fn format_number(out: &mut String, value: f64) {
    let _ = write!(out, "{value}");
}

fn write_position(out: &mut String, p: &Position) {
    format_number(out, p.x);
    out.push(' ');
    format_number(out, p.y);
    if let Some(z) = p.z {
        out.push(' ');
        format_number(out, z);
    }
    if let Some(m) = p.m {
        out.push(' ');
        format_number(out, m);
    }
}

fn write_ring(out: &mut String, ring: &[Position]) {
    if ring.is_empty() {
        out.push_str("EMPTY");
        return;
    }
    out.push('(');
    for (i, p) in ring.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        write_position(out, p);
    }
    out.push(')');
}

fn write_rings(out: &mut String, rings: &[Vec<Position>]) {
    if rings.is_empty() {
        out.push_str("EMPTY");
        return;
    }
    out.push('(');
    for (i, ring) in rings.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        write_ring(out, ring);
    }
    out.push(')');
}

impl Geometry {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Geometry::Point(_) => "POINT",
            Geometry::LineString(_) => "LINESTRING",
            Geometry::Polygon(_) => "POLYGON",
            Geometry::MultiPoint(_) => "MULTIPOINT",
            Geometry::MultiLineString(_) => "MULTILINESTRING",
            Geometry::MultiPolygon(_) => "MULTIPOLYGON",
            Geometry::Collection(_) => "GEOMETRYCOLLECTION",
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        match self {
            Geometry::Point(p) => p.is_none(),
            Geometry::LineString(l) => l.is_empty(),
            Geometry::Polygon(r) => r.is_empty(),
            Geometry::MultiPoint(p) => p.is_empty(),
            Geometry::MultiLineString(l) => l.is_empty(),
            Geometry::MultiPolygon(p) => p.is_empty(),
            Geometry::Collection(g) => g.is_empty(),
        }
    }

    pub(crate) fn for_each_position(&self, each: &mut dyn FnMut(&Position)) {
        match self {
            Geometry::Point(p) => p.iter().for_each(each),
            Geometry::LineString(l) => l.iter().for_each(each),
            Geometry::Polygon(r) => r.iter().flatten().for_each(each),
            Geometry::MultiPoint(p) => p.iter().for_each(each),
            Geometry::MultiLineString(l) => l.iter().flatten().for_each(each),
            Geometry::MultiPolygon(p) => p.iter().flatten().flatten().for_each(each),
            Geometry::Collection(g) => g.iter().for_each(|g| g.for_each_position(each)),
        }
    }

    pub(crate) fn dimension_suffix(&self) -> &'static str {
        let mut seen: [bool; 4] = [false; 4];
        self.for_each_position(&mut |p| {
            seen[usize::from(p.z.is_some()) + 2 * usize::from(p.m.is_some())] = true;
        });
        if seen.iter().filter(|found| **found).count() != 1 {
            return "";
        }
        match seen.iter().position(|found| *found) {
            Some(1) => " Z",
            Some(2) => " M",
            Some(3) => " ZM",
            _ => "",
        }
    }

    pub(crate) fn normalize(&mut self) -> Dropped {
        let mut dropped = Dropped::default();
        match self {
            Geometry::Collection(parts) => {
                for part in parts {
                    dropped.add(part.normalize());
                }
            }
            leaf => {
                let (mut total, mut with_z, mut with_m) = (0u64, 0u64, 0u64);
                leaf.for_each_position(&mut |p| {
                    total += 1;
                    with_z += u64::from(p.z.is_some());
                    with_m += u64::from(p.m.is_some());
                });
                let strip_z = with_z != 0 && with_z != total;
                let strip_m = with_m != 0 && with_m != total;
                if strip_z || strip_m {
                    dropped.z = if strip_z { with_z } else { 0 };
                    dropped.m = if strip_m { with_m } else { 0 };
                    leaf.for_each_position_mut(&mut |p| {
                        if strip_z {
                            p.z = None;
                        }
                        if strip_m {
                            p.m = None;
                        }
                    });
                }
            }
        }
        dropped
    }

    pub(crate) fn for_each_position_mut(&mut self, each: &mut dyn FnMut(&mut Position)) {
        match self {
            Geometry::Point(p) => p.iter_mut().for_each(each),
            Geometry::LineString(l) => l.iter_mut().for_each(each),
            Geometry::Polygon(r) => r.iter_mut().flatten().for_each(each),
            Geometry::MultiPoint(p) => p.iter_mut().for_each(each),
            Geometry::MultiLineString(l) => l.iter_mut().flatten().for_each(each),
            Geometry::MultiPolygon(p) => p.iter_mut().flatten().flatten().for_each(each),
            Geometry::Collection(g) => g.iter_mut().for_each(|g| g.for_each_position_mut(each)),
        }
    }

    pub(crate) fn to_wkt(&self) -> String {
        let mut out = String::new();
        self.write_wkt(&mut out, "");
        out
    }

    fn write_wkt(&self, out: &mut String, collection_suffix: &str) {
        let suffix = match self.dimension_suffix() {
            "" => collection_suffix,
            own => own,
        };
        out.push_str(self.name());
        out.push_str(suffix);
        out.push(' ');
        if self.is_empty() {
            out.push_str("EMPTY");
            return;
        }
        match self {
            Geometry::Point(Some(p)) => {
                out.push('(');
                write_position(out, p);
                out.push(')');
            }
            Geometry::Point(None) => {}
            Geometry::LineString(l) => write_ring(out, l),
            Geometry::Polygon(r) => write_rings(out, r),
            Geometry::MultiPoint(points) => {
                out.push('(');
                for (i, p) in points.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push('(');
                    write_position(out, p);
                    out.push(')');
                }
                out.push(')');
            }
            Geometry::MultiLineString(l) => write_rings(out, l),
            Geometry::MultiPolygon(polygons) => {
                out.push('(');
                for (i, rings) in polygons.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_rings(out, rings);
                }
                out.push(')');
            }
            Geometry::Collection(parts) => {
                out.push('(');
                for (i, part) in parts.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    part.write_wkt(out, suffix);
                }
                out.push(')');
            }
        }
    }
}
