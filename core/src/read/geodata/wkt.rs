use super::model::{Geometry, Position, Vertices, MAX_GEOMETRY_DEPTH};

const CURVE_TYPES: [&str; 8] = [
    "CIRCULARSTRING",
    "COMPOUNDCURVE",
    "CURVEPOLYGON",
    "MULTICURVE",
    "MULTISURFACE",
    "POLYHEDRALSURFACE",
    "TIN",
    "TRIANGLE",
];

struct Parser<'a> {
    text: &'a [u8],
    at: usize,
    vertices: &'a mut Vertices,
}

#[derive(Clone, Copy, PartialEq)]
struct Dims {
    z: bool,
    m: bool,
}

pub(crate) fn parse(text: &str, vertices: &mut Vertices) -> Result<Geometry, String> {
    let mut parser = Parser {
        text: text.as_bytes(),
        at: 0,
        vertices,
    };
    let geometry = parser.geometry(0)?;
    parser.skip_space();
    if parser.at != parser.text.len() {
        return Err(format!(
            "unexpected text after the geometry at character {}",
            parser.at + 1
        ));
    }
    Ok(geometry)
}

impl Parser<'_> {
    fn skip_space(&mut self) {
        while self.text.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_space();
        self.text.get(self.at).copied()
    }

    fn expect(&mut self, byte: u8) -> Result<(), String> {
        if self.peek() == Some(byte) {
            self.at += 1;
            Ok(())
        } else {
            Err(format!(
                "expected '{}' at character {}",
                byte as char,
                self.at + 1
            ))
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        if found {
            self.at += 1;
        }
        found
    }

    fn word(&mut self) -> String {
        self.skip_space();
        let start = self.at;
        while self.text.get(self.at).is_some_and(u8::is_ascii_alphabetic) {
            self.at += 1;
        }
        String::from_utf8_lossy(&self.text[start..self.at]).to_ascii_uppercase()
    }

    fn peek_word(&mut self) -> String {
        let at = self.at;
        let word = self.word();
        self.at = at;
        word
    }

    fn number(&mut self) -> Result<f64, String> {
        self.skip_space();
        let start = self.at;
        while self
            .text
            .get(self.at)
            .is_some_and(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b'e' | b'E'))
        {
            self.at += 1;
        }
        let token = std::str::from_utf8(&self.text[start..self.at]).unwrap_or("");
        match token.parse::<f64>() {
            Ok(value) if value.is_finite() => Ok(value),
            _ => Err(format!(
                "expected a finite number at character {}",
                start + 1
            )),
        }
    }

    fn position(&mut self, dims: Dims) -> Result<Position, String> {
        let x = self.number()?;
        let y = self.number()?;
        let mut position = Position {
            x,
            y,
            z: None,
            m: None,
        };
        if dims.z {
            position.z = Some(self.number()?);
        }
        if dims.m {
            position.m = Some(self.number()?);
        }
        if !dims.z && !dims.m {
            let next = self.peek();
            if next.is_some_and(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.')) {
                position.z = Some(self.number()?);
                if self
                    .peek()
                    .is_some_and(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.'))
                {
                    position.m = Some(self.number()?);
                }
            }
        }
        self.vertices.add(1)?;
        Ok(position)
    }

    fn positions(&mut self, dims: Dims) -> Result<Vec<Position>, String> {
        if self.empty() {
            return Ok(Vec::new());
        }
        self.expect(b'(')?;
        let mut out = vec![self.position(dims)?];
        while self.eat(b',') {
            out.push(self.position(dims)?);
        }
        self.expect(b')')?;
        Ok(out)
    }

    fn empty(&mut self) -> bool {
        if self.peek_word() == "EMPTY" {
            self.word();
            true
        } else {
            false
        }
    }

    fn rings(&mut self, dims: Dims) -> Result<Vec<Vec<Position>>, String> {
        if self.empty() {
            return Ok(Vec::new());
        }
        self.expect(b'(')?;
        let mut out = vec![self.positions(dims)?];
        while self.eat(b',') {
            out.push(self.positions(dims)?);
        }
        self.expect(b')')?;
        Ok(out)
    }

    fn geometry(&mut self, depth: usize) -> Result<Geometry, String> {
        if depth > MAX_GEOMETRY_DEPTH {
            return Err(format!(
                "geometries nested deeper than {MAX_GEOMETRY_DEPTH} levels"
            ));
        }
        let name = self.word();
        if CURVE_TYPES.contains(&name.as_str()) {
            return Err(format!(
                "the geometry type {name} is a curve, surface or mesh type that Iqleb does not convert"
            ));
        }
        let dims = match self.peek_word().as_str() {
            "Z" => Dims { z: true, m: false },
            "M" => Dims { z: false, m: true },
            "ZM" => Dims { z: true, m: true },
            _ => Dims { z: false, m: false },
        };
        if dims.z || dims.m {
            self.word();
        }
        match name.as_str() {
            "POINT" => {
                if self.empty() {
                    return Ok(Geometry::Point(None));
                }
                self.expect(b'(')?;
                let p = self.position(dims)?;
                self.expect(b')')?;
                Ok(Geometry::Point(Some(p)))
            }
            "LINESTRING" => Ok(Geometry::LineString(self.positions(dims)?)),
            "POLYGON" => Ok(Geometry::Polygon(self.rings(dims)?)),
            "MULTIPOINT" => {
                if self.empty() {
                    return Ok(Geometry::MultiPoint(Vec::new()));
                }
                self.expect(b'(')?;
                let mut points = Vec::new();
                loop {
                    let wrapped = self.eat(b'(');
                    points.push(self.position(dims)?);
                    if wrapped {
                        self.expect(b')')?;
                    }
                    if !self.eat(b',') {
                        break;
                    }
                }
                self.expect(b')')?;
                Ok(Geometry::MultiPoint(points))
            }
            "MULTILINESTRING" => Ok(Geometry::MultiLineString(self.rings(dims)?)),
            "MULTIPOLYGON" => {
                if self.empty() {
                    return Ok(Geometry::MultiPolygon(Vec::new()));
                }
                self.expect(b'(')?;
                let mut polygons = vec![self.rings(dims)?];
                while self.eat(b',') {
                    polygons.push(self.rings(dims)?);
                }
                self.expect(b')')?;
                Ok(Geometry::MultiPolygon(polygons))
            }
            "GEOMETRYCOLLECTION" => {
                if self.empty() {
                    return Ok(Geometry::Collection(Vec::new()));
                }
                self.expect(b'(')?;
                let mut parts = vec![self.geometry(depth + 1)?];
                while self.eat(b',') {
                    parts.push(self.geometry(depth + 1)?);
                }
                self.expect(b')')?;
                Ok(Geometry::Collection(parts))
            }
            "" => Err(format!(
                "expected a geometry type at character {}",
                self.at + 1
            )),
            other => Err(format!("the geometry type {other} is not supported")),
        }
    }
}
