use super::model::{Geometry, Position, Vertices, MAX_GEOMETRY_DEPTH};

const EWKB_Z: u32 = 0x8000_0000;
const EWKB_M: u32 = 0x4000_0000;
const EWKB_SRID: u32 = 0x2000_0000;

#[derive(Clone, Copy)]
struct Order(bool);

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn remaining(&self) -> u64 {
        (self.bytes.len() - self.at) as u64
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let end = self
            .at
            .checked_add(N)
            .filter(|end| *end <= self.bytes.len())
            .ok_or_else(|| "the geometry ends inside a value".to_owned())?;
        let mut raw = [0u8; N];
        raw.copy_from_slice(&self.bytes[self.at..end]);
        self.at = end;
        Ok(raw)
    }

    fn u32(&mut self, order: Order) -> Result<u32, String> {
        let raw = self.take::<4>()?;
        Ok(if order.0 {
            u32::from_le_bytes(raw)
        } else {
            u32::from_be_bytes(raw)
        })
    }

    fn f64(&mut self, order: Order) -> Result<f64, String> {
        let raw = self.take::<8>()?;
        Ok(if order.0 {
            f64::from_le_bytes(raw)
        } else {
            f64::from_be_bytes(raw)
        })
    }

    fn order(&mut self) -> Result<Order, String> {
        match self.take::<1>()?[0] {
            0 => Ok(Order(false)),
            1 => Ok(Order(true)),
            other => Err(format!("a byte-order marker of {other}, not 0 or 1")),
        }
    }

    fn count(&mut self, order: Order, unit: u64, what: &str) -> Result<usize, String> {
        let declared = self.u32(order)?;
        if u64::from(declared) * unit > self.remaining() {
            return Err(format!(
                "it declares {declared} {what}, more than the {} bytes left hold",
                self.remaining()
            ));
        }
        Ok(declared as usize)
    }
}

fn curve_name(code: u32) -> Option<&'static str> {
    Some(match code {
        8 => "CircularString",
        9 => "CompoundCurve",
        10 => "CurvePolygon",
        11 => "MultiCurve",
        12 => "MultiSurface",
        13 => "Curve",
        14 => "Surface",
        15 => "PolyhedralSurface",
        16 => "TIN",
        17 => "Triangle",
        _ => return None,
    })
}

#[derive(Clone, Copy)]
struct Dimensions {
    z: bool,
    m: bool,
}

impl Dimensions {
    fn width(self) -> u64 {
        16 + 8 * u64::from(self.z) + 8 * u64::from(self.m)
    }
}

fn raw_position(reader: &mut Reader, order: Order, dims: Dimensions) -> Result<Position, String> {
    let x = reader.f64(order)?;
    let y = reader.f64(order)?;
    let z = if dims.z {
        Some(reader.f64(order)?).filter(|z| !z.is_nan())
    } else {
        None
    };
    let m = if dims.m {
        Some(reader.f64(order)?).filter(|m| !m.is_nan())
    } else {
        None
    };
    Ok(Position { x, y, z, m })
}

fn checked(point: Position) -> Result<Position, String> {
    let finite = point.x.is_finite()
        && point.y.is_finite()
        && point.z.is_none_or(f64::is_finite)
        && point.m.is_none_or(f64::is_finite);
    if finite {
        Ok(point)
    } else {
        Err("a coordinate is not a finite number".to_owned())
    }
}

fn position(reader: &mut Reader, order: Order, dims: Dimensions) -> Result<Position, String> {
    checked(raw_position(reader, order, dims)?)
}

fn positions(
    reader: &mut Reader,
    order: Order,
    dims: Dimensions,
    vertices: &mut Vertices,
) -> Result<Vec<Position>, String> {
    let count = reader.count(order, dims.width(), "points")?;
    vertices.add(count)?;
    let mut points = Vec::new();
    for _ in 0..count {
        points.push(position(reader, order, dims)?);
    }
    Ok(points)
}

fn rings(
    reader: &mut Reader,
    order: Order,
    dims: Dimensions,
    vertices: &mut Vertices,
) -> Result<Vec<Vec<Position>>, String> {
    let count = reader.count(order, 4, "rings")?;
    let mut rings = Vec::new();
    for _ in 0..count {
        rings.push(positions(reader, order, dims, vertices)?);
    }
    Ok(rings)
}

fn geometry(
    reader: &mut Reader,
    vertices: &mut Vertices,
    depth: usize,
) -> Result<Geometry, String> {
    if depth > MAX_GEOMETRY_DEPTH {
        return Err(format!(
            "geometries nest deeper than {MAX_GEOMETRY_DEPTH} levels"
        ));
    }
    let order = reader.order()?;
    let raw = reader.u32(order)?;
    let mut dims = Dimensions {
        z: raw & EWKB_Z != 0,
        m: raw & EWKB_M != 0,
    };
    let mut code = raw & !(EWKB_Z | EWKB_M | EWKB_SRID);
    if code >= 1000 {
        match code / 1000 {
            1 => dims.z = true,
            2 => dims.m = true,
            3 => {
                dims.z = true;
                dims.m = true;
            }
            other => {
                return Err(format!(
                    "geometry type {code} has the dimension code {other}"
                ))
            }
        }
        code %= 1000;
    }
    if raw & EWKB_SRID != 0 {
        reader.u32(order)?;
    }
    match code {
        1 => {
            let point = raw_position(reader, order, dims)?;
            if point.x.is_nan() && point.y.is_nan() {
                return Ok(Geometry::Point(None));
            }
            vertices.add(1)?;
            Ok(Geometry::Point(Some(checked(point)?)))
        }
        2 => Ok(Geometry::LineString(positions(
            reader, order, dims, vertices,
        )?)),
        3 => Ok(Geometry::Polygon(rings(reader, order, dims, vertices)?)),
        4 => {
            let count = reader.count(order, 5, "points")?;
            let mut points = Vec::new();
            for _ in 0..count {
                match geometry(reader, vertices, depth + 1)? {
                    Geometry::Point(Some(point)) => points.push(point),
                    Geometry::Point(None) => {}
                    other => {
                        return Err(format!("a MultiPoint holds a {}", other.name()));
                    }
                }
            }
            Ok(Geometry::MultiPoint(points))
        }
        5 => {
            let count = reader.count(order, 9, "lines")?;
            let mut lines = Vec::new();
            for _ in 0..count {
                match geometry(reader, vertices, depth + 1)? {
                    Geometry::LineString(line) => lines.push(line),
                    other => return Err(format!("a MultiLineString holds a {}", other.name())),
                }
            }
            Ok(Geometry::MultiLineString(lines))
        }
        6 => {
            let count = reader.count(order, 9, "polygons")?;
            let mut polygons = Vec::new();
            for _ in 0..count {
                match geometry(reader, vertices, depth + 1)? {
                    Geometry::Polygon(polygon) => polygons.push(polygon),
                    other => return Err(format!("a MultiPolygon holds a {}", other.name())),
                }
            }
            Ok(Geometry::MultiPolygon(polygons))
        }
        7 => {
            let count = reader.count(order, 5, "geometries")?;
            let mut parts = Vec::new();
            for _ in 0..count {
                parts.push(geometry(reader, vertices, depth + 1)?);
            }
            Ok(Geometry::Collection(parts))
        }
        other => Err(match curve_name(other) {
            Some(name) => format!("a {name} (geometry type {other}), which Iqleb does not read"),
            None => format!("geometry type {other}, which Iqleb does not read"),
        }),
    }
}

pub(crate) fn decode(bytes: &[u8], vertices: &mut Vertices) -> Result<Geometry, String> {
    let mut reader = Reader { bytes, at: 0 };
    let decoded = geometry(&mut reader, vertices, 0)?;
    if reader.remaining() != 0 {
        return Err(format!("{} bytes follow the geometry", reader.remaining()));
    }
    Ok(decoded)
}
