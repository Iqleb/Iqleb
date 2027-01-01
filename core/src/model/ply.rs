use super::error::ModelError;
use super::limits::{
    Cancel, ModelLimits, MAX_ELEMENTS, MAX_FACES, MAX_HEADER_LINES, MAX_PROPERTIES, MAX_VERTICES,
};
use super::polygon::{fan_start, INEXACT, MAX_TRIED_CORNERS};
use super::text::{clip, plain};
use super::Model;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl Kind {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "char" | "int8" => Self::I8,
            "uchar" | "uint8" => Self::U8,
            "short" | "int16" => Self::I16,
            "ushort" | "uint16" => Self::U16,
            "int" | "int32" => Self::I32,
            "uint" | "uint32" => Self::U32,
            "float" | "float32" => Self::F32,
            "double" | "float64" => Self::F64,
            _ => return None,
        })
    }

    fn size(self) -> usize {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::I32 | Self::U32 | Self::F32 => 4,
            Self::F64 => 8,
        }
    }
}

enum Prop {
    Scalar(Kind, String),
    List(Kind, Kind, String),
}

impl Prop {
    fn name(&self) -> &str {
        match self {
            Self::Scalar(_, name) | Self::List(_, _, name) => name,
        }
    }

    fn min_bytes(&self, ascii: bool) -> usize {
        match self {
            Self::Scalar(kind, _) => {
                if ascii {
                    2
                } else {
                    kind.size()
                }
            }
            Self::List(count, _, _) => {
                if ascii {
                    2
                } else {
                    count.size()
                }
            }
        }
    }
}

struct Element {
    name: String,
    count: usize,
    props: Vec<Prop>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Ascii,
    Little,
    Big,
}

struct Header {
    encoding: Encoding,
    elements: Vec<Element>,
    comments: Vec<String>,
    info: u64,
    body: usize,
}

fn header_name(token: &str) -> Result<String, ModelError> {
    if token.len() <= 64 && token.bytes().all(|b| b.is_ascii_graphic()) {
        Ok(token.to_owned())
    } else {
        Err(ModelError::refused(
            "model-ply-header",
            format!(
                "The PLY header has a name that is too long or not plain text: '{}'.",
                clip(token)
            ),
        ))
    }
}

fn header_error(line: usize, what: &str) -> ModelError {
    ModelError::damaged(format!("PLY header line {line}: {what}"))
}

fn read_header(data: &[u8], limits: &ModelLimits) -> Result<Header, ModelError> {
    let mut start = 0usize;
    let mut number = 0usize;
    let mut header = Header {
        encoding: Encoding::Ascii,
        elements: Vec::new(),
        comments: Vec::new(),
        info: 0,
        body: 0,
    };
    let mut saw_format = false;
    loop {
        number += 1;
        if number > MAX_HEADER_LINES {
            return Err(ModelError::refused(
                "model-ply-header",
                "The PLY header has more lines than Iqleb accepts.",
            ));
        }
        let end = data[start..]
            .iter()
            .position(|&b| b == b'\n')
            .ok_or_else(|| ModelError::damaged("the PLY header never reaches 'end_header'"))?;
        limits.check_line(number, end)?;
        let raw = &data[start..start + end];
        let line = std::str::from_utf8(raw.strip_suffix(b"\r").unwrap_or(raw))
            .map_err(|_| header_error(number, "it is not valid UTF-8 text"))?;
        start += end + 1;
        if number == 1 {
            if line != "ply" {
                return Err(ModelError::damaged("a PLY file starts with 'ply'"));
            }
            continue;
        }
        let words: Vec<&str> = line.split_ascii_whitespace().collect();
        match words.as_slice() {
            [] => {}
            ["end_header"] => break,
            ["format", name, "1.0"] => {
                header.encoding = match *name {
                    "ascii" => Encoding::Ascii,
                    "binary_little_endian" => Encoding::Little,
                    "binary_big_endian" => Encoding::Big,
                    _ => return Err(header_error(number, "unknown format")),
                };
                saw_format = true;
            }
            ["comment", ..] => header.comments.push(
                line.trim_start()
                    .strip_prefix("comment")
                    .unwrap_or("")
                    .trim()
                    .to_owned(),
            ),
            ["obj_info", ..] => header.info += 1,
            ["element", name, count] => {
                if header.elements.len() >= MAX_ELEMENTS {
                    return Err(ModelError::refused(
                        "model-ply-header",
                        "The PLY header has more elements than Iqleb accepts.",
                    ));
                }
                let count: usize = count
                    .parse()
                    .map_err(|_| header_error(number, "bad element count"))?;
                header.elements.push(Element {
                    name: header_name(name)?,
                    count,
                    props: Vec::new(),
                });
            }
            ["property", rest @ ..] => {
                let element = header
                    .elements
                    .last_mut()
                    .ok_or_else(|| header_error(number, "a property before any element"))?;
                if element.props.len() >= MAX_PROPERTIES {
                    return Err(ModelError::refused(
                        "model-ply-header",
                        "The PLY header has more properties in one element than Iqleb accepts.",
                    ));
                }
                let kind = |name: &str| {
                    Kind::parse(name).ok_or_else(|| header_error(number, "unknown property type"))
                };
                let property = match rest {
                    ["list", count, item, name] => {
                        Prop::List(kind(count)?, kind(item)?, header_name(name)?)
                    }
                    [ty, name] => Prop::Scalar(kind(ty)?, header_name(name)?),
                    _ => return Err(header_error(number, "bad property")),
                };
                if element.name == "vertex"
                    && element.props.iter().any(|p| p.name() == property.name())
                {
                    return Err(header_error(
                        number,
                        &format!("repeated vertex property '{}'", property.name()),
                    ));
                }
                element.props.push(property);
            }
            _ => return Err(header_error(number, "unknown statement")),
        }
    }
    if !saw_format {
        return Err(ModelError::damaged("the PLY header has no 'format' line"));
    }
    if header
        .elements
        .iter()
        .any(|element| element.props.is_empty())
    {
        return Err(ModelError::damaged("a PLY element has no properties"));
    }
    header.body = start;
    Ok(header)
}

enum Source<'a> {
    Binary {
        data: &'a [u8],
        at: usize,
        big: bool,
    },
    Ascii {
        tokens: std::str::SplitAsciiWhitespace<'a>,
        remaining: usize,
    },
}

impl Source<'_> {
    fn remaining(&self) -> usize {
        match self {
            Self::Binary { data, at, .. } => data.len() - at,
            Self::Ascii { remaining, .. } => *remaining,
        }
    }

    fn trailing(&mut self) -> u64 {
        match self {
            Self::Binary { data, at, .. } => {
                let rest = &data[*at..];
                if rest.iter().all(u8::is_ascii_whitespace) {
                    0
                } else {
                    rest.len() as u64
                }
            }
            Self::Ascii { tokens, .. } => tokens.map(|token| token.len() as u64 + 1).sum(),
        }
    }

    fn value(&mut self, kind: Kind) -> Result<f64, ModelError> {
        match self {
            Self::Binary { data, at, big } => {
                let size = kind.size();
                let bytes = data
                    .get(*at..*at + size)
                    .ok_or_else(|| ModelError::damaged("the PLY data ends early"))?;
                *at += size;
                let mut buffer = [0u8; 8];
                buffer[..size].copy_from_slice(bytes);
                if *big {
                    buffer[..size].reverse();
                }
                Ok(match kind {
                    Kind::I8 => f64::from(buffer[0] as i8),
                    Kind::U8 => f64::from(buffer[0]),
                    Kind::I16 => f64::from(i16::from_le_bytes([buffer[0], buffer[1]])),
                    Kind::U16 => f64::from(u16::from_le_bytes([buffer[0], buffer[1]])),
                    Kind::I32 => f64::from(i32::from_le_bytes([
                        buffer[0], buffer[1], buffer[2], buffer[3],
                    ])),
                    Kind::U32 => f64::from(u32::from_le_bytes([
                        buffer[0], buffer[1], buffer[2], buffer[3],
                    ])),
                    Kind::F32 => f64::from(f32::from_le_bytes([
                        buffer[0], buffer[1], buffer[2], buffer[3],
                    ])),
                    Kind::F64 => f64::from_le_bytes(buffer),
                })
            }
            Self::Ascii { tokens, remaining } => {
                let token = tokens
                    .next()
                    .ok_or_else(|| ModelError::damaged("the PLY data ends early"))?;
                *remaining = remaining.saturating_sub(token.len() + 1);
                token
                    .parse::<f64>()
                    .map_err(|_| ModelError::damaged(format!("'{}' is not a number", clip(token))))
            }
        }
    }

    fn index(&mut self, kind: Kind) -> Result<u32, ModelError> {
        let value = self.value(kind)?;
        if value >= 0.0 && value.fract() == 0.0 && value <= f64::from(u32::MAX) {
            Ok(value as u32)
        } else {
            Err(ModelError::damaged(format!(
                "'{value}' is not an index or a count"
            )))
        }
    }
}

#[derive(Clone, Copy)]
enum Role {
    X,
    Y,
    Z,
    Nx,
    Ny,
    Nz,
    Red,
    Green,
    Blue,
    Alpha,
    Other,
}

fn vertex_roles(element: &Element) -> Vec<Role> {
    let role = |prop: &Prop| match prop {
        Prop::Scalar(kind, name) => match name.as_str() {
            "x" => Role::X,
            "y" => Role::Y,
            "z" => Role::Z,
            "nx" => Role::Nx,
            "ny" => Role::Ny,
            "nz" => Role::Nz,
            "red" if *kind == Kind::U8 => Role::Red,
            "green" if *kind == Kind::U8 => Role::Green,
            "blue" if *kind == Kind::U8 => Role::Blue,
            "alpha" if *kind == Kind::U8 => Role::Alpha,
            _ => Role::Other,
        },
        Prop::List(..) => Role::Other,
    };
    let mut roles: Vec<Role> = element.props.iter().map(role).collect();
    let has = |wanted: &[Role], roles: &[Role]| {
        wanted.iter().all(|w| {
            roles
                .iter()
                .any(|r| std::mem::discriminant(r) == std::mem::discriminant(w))
        })
    };
    for group in [
        &[Role::Nx, Role::Ny, Role::Nz][..],
        &[Role::Red, Role::Green, Role::Blue][..],
    ] {
        if !has(group, &roles) {
            for r in &mut roles {
                if group
                    .iter()
                    .any(|w| std::mem::discriminant(w) == std::mem::discriminant(r))
                {
                    *r = Role::Other;
                }
            }
        }
    }
    if !roles.iter().any(|r| matches!(r, Role::Red)) {
        for r in &mut roles {
            if matches!(r, Role::Alpha) {
                *r = Role::Other;
            }
        }
    }
    roles
}

pub(super) fn read(
    data: &[u8],
    limits: &ModelLimits,
    cancel: &Cancel,
) -> Result<Model, ModelError> {
    let header = read_header(data, limits)?;
    let body = &data[header.body..];
    let ascii = header.encoding == Encoding::Ascii;
    let mut source = if ascii {
        let text = std::str::from_utf8(body)
            .map_err(|_| ModelError::damaged("the PLY data is not valid UTF-8 text"))?;
        let header_lines = data[..header.body].iter().filter(|&&b| b == b'\n').count();
        for (number, line) in text.split('\n').enumerate() {
            limits.check_line(header_lines + number + 1, line.len())?;
        }
        Source::Ascii {
            tokens: text.split_ascii_whitespace(),
            remaining: body.len(),
        }
    } else {
        Source::Binary {
            data: body,
            at: 0,
            big: header.encoding == Encoding::Big,
        }
    };
    let mut model = Model {
        header: header.comments.clone(),
        ..Model::default()
    };
    model.drop_feature("obj_info lines", header.info);
    let mut seen_vertex = false;
    let mut polygons = Vec::new();
    let vertex_count = header
        .elements
        .iter()
        .find(|element| element.name == "vertex")
        .map_or(0, |element| element.count);
    for element in &header.elements {
        let row_min: usize = element.props.iter().map(|p| p.min_bytes(ascii)).sum();
        let rows = element.count;
        if rows > (source.remaining() + usize::from(ascii)) / row_min.max(1) {
            return Err(ModelError::refused(
                "model-ply-count",
                format!(
                    "The PLY element '{}' declares {rows} rows, more than the {} bytes left in the file can hold.",
                    element.name,
                    source.remaining()
                ),
            ));
        }
        match element.name.as_str() {
            "vertex" if !seen_vertex => {
                seen_vertex = true;
                limits.check_vertices(rows)?;
                read_vertices(&mut model, element, rows, &mut source, limits, cancel)?;
            }
            "face" if model.triangles.is_empty() => {
                limits.check_faces(rows)?;
                polygons = read_faces(
                    &mut model,
                    element,
                    rows,
                    vertex_count,
                    &mut source,
                    limits,
                    cancel,
                )?;
            }
            _ => {
                skip(&mut source, element, rows, limits, cancel)?;
                model.drop_feature(&format!("element '{}'", element.name), rows as u64);
            }
        }
    }
    if !seen_vertex {
        return Err(ModelError::damaged("the PLY file has no 'vertex' element"));
    }
    choose_fans(&mut model, &polygons, cancel)?;
    model.drop_feature("data after the last element", source.trailing());
    Ok(model)
}

fn choose_fans(
    model: &mut Model,
    polygons: &[(u32, u32)],
    cancel: &Cancel,
) -> Result<(), ModelError> {
    let mut inexact = 0;
    for (at, &(first, count)) in polygons.iter().enumerate() {
        cancel.tick(at)?;
        let fan = &mut model.triangles[first as usize..][..count as usize];
        let corner = |at: usize| match at {
            0 => fan[0][0],
            1 => fan[0][1],
            _ => fan[at - 2][2],
        };
        let corners = fan.len() + 2;
        match fan_start(corners, |at| model.positions[corner(at) as usize]) {
            Some(0) => {}
            Some(start) => {
                let mut turned = [0u32; MAX_TRIED_CORNERS];
                for (at, slot) in turned[..corners].iter_mut().enumerate() {
                    *slot = corner((start + at) % corners);
                }
                for (triangle, edge) in fan.iter_mut().zip(turned[1..].windows(2)) {
                    *triangle = [turned[0], edge[0], edge[1]];
                }
            }
            None => inexact += 1,
        }
    }
    model.represent(INEXACT, inexact);
    Ok(())
}

fn read_row(
    source: &mut Source,
    element: &Element,
    limits: &ModelLimits,
    mut visit: impl FnMut(usize, &[f64]),
) -> Result<(), ModelError> {
    let mut items = Vec::new();
    for (position, prop) in element.props.iter().enumerate() {
        match prop {
            Prop::Scalar(kind, _) => {
                let value = source.value(*kind)?;
                visit(position, &[value]);
            }
            Prop::List(count, item, _) => {
                let n = source.index(*count)? as usize;
                limits.check_faces(n.saturating_sub(2))?;
                let min = if matches!(source, Source::Ascii { .. }) {
                    1
                } else {
                    item.size()
                };
                if n > source.remaining() / min {
                    return Err(ModelError::refused(
                        "model-ply-count",
                        format!("A PLY list declares {n} items, more than the bytes left in the file can hold."),
                    ));
                }
                items.clear();
                for _ in 0..n {
                    items.push(source.value(*item)?);
                }
                visit(position, &items);
            }
        }
    }
    Ok(())
}

fn skip(
    source: &mut Source,
    element: &Element,
    rows: usize,
    limits: &ModelLimits,
    cancel: &Cancel,
) -> Result<(), ModelError> {
    for row in 0..rows {
        cancel.tick(row)?;
        read_row(source, element, limits, |_, _| {})?;
    }
    Ok(())
}

fn read_vertices(
    model: &mut Model,
    element: &Element,
    rows: usize,
    source: &mut Source,
    limits: &ModelLimits,
    cancel: &Cancel,
) -> Result<(), ModelError> {
    let roles = vertex_roles(element);
    let has = |wanted: fn(&Role) -> bool| roles.iter().any(wanted);
    if !(has(|r| matches!(r, Role::X))
        && has(|r| matches!(r, Role::Y))
        && has(|r| matches!(r, Role::Z)))
    {
        return Err(ModelError::damaged(
            "the PLY vertex element lacks x, y or z",
        ));
    }
    let wants_normals = has(|r| matches!(r, Role::Nx));
    let wants_colors = has(|r| matches!(r, Role::Red));
    let wide = ["x", "y", "z"].map(|axis| {
        element
            .props
            .iter()
            .any(|p| matches!(p, Prop::Scalar(kind, name) if name == axis && *kind != Kind::F32))
    });
    let mut positions = Vec::with_capacity(rows.min(MAX_VERTICES));
    let mut normals = Vec::new();
    let mut colors = Vec::new();
    let mut narrowed = 0u64;
    for row in 0..rows {
        cancel.tick(row)?;
        let mut p = [0.0f64; 3];
        let mut n = [0.0f64; 3];
        let mut c = [0u8, 0, 0, 255];
        let mut bad_channel = None;
        read_row(source, element, limits, |at, values| {
            let mut channel = |slot: usize| match u8::try_from(values[0] as i64)
                .ok()
                .filter(|byte| f64::from(*byte) == values[0])
            {
                Some(byte) => c[slot] = byte,
                None => bad_channel = Some(values[0]),
            };
            if matches!(roles[at], Role::Other) {
                return;
            }
            let value = values[0];
            match roles[at] {
                Role::X => p[0] = value,
                Role::Y => p[1] = value,
                Role::Z => p[2] = value,
                Role::Nx => n[0] = value,
                Role::Ny => n[1] = value,
                Role::Nz => n[2] = value,
                Role::Red => channel(0),
                Role::Green => channel(1),
                Role::Blue => channel(2),
                Role::Alpha => channel(3),
                Role::Other => {}
            }
        })?;
        if let Some(value) = bad_channel {
            return Err(ModelError::damaged(format!(
                "vertex {row} has the colour value {value}, which is not a whole number from 0 to 255"
            )));
        }
        let position = p.map(|v| v as f32);
        narrowed += (0..3)
            .filter(|&axis| wide[axis] && f64::from(position[axis]) != p[axis])
            .count() as u64;
        positions.push(super::text::finite_all(position, "vertex coordinate", row)?);
        if wants_normals {
            normals.push(super::text::finite_all(
                n.map(|v| v as f32),
                "vertex normal",
                row,
            )?);
        }
        if wants_colors {
            colors.push(c);
        }
    }
    for (position, prop) in element.props.iter().enumerate() {
        if matches!(roles[position], Role::Other) {
            model.drop_feature(&format!("vertex property '{}'", prop.name()), rows as u64);
        }
    }
    model.drop_feature(super::text::NARROWED, narrowed);
    model.positions = positions;
    model.normals = wants_normals.then_some(normals);
    model.colors = wants_colors.then_some(colors);
    Ok(())
}

fn read_faces(
    model: &mut Model,
    element: &Element,
    rows: usize,
    vertices: usize,
    source: &mut Source,
    limits: &ModelLimits,
    cancel: &Cancel,
) -> Result<Vec<(u32, u32)>, ModelError> {
    let list = element
        .props
        .iter()
        .position(|p| matches!(p, Prop::List(_, _, name) if name == "vertex_indices" || name == "vertex_index"))
        .ok_or_else(|| ModelError::damaged("the PLY face element has no 'vertex_indices' list"))?;
    let mut triangles: Vec<[u32; 3]> = Vec::with_capacity(rows.min(MAX_FACES));
    let mut polygons = Vec::new();
    for row in 0..rows {
        cancel.tick(row)?;
        let mut corners: Vec<u32> = Vec::new();
        let mut failure = None;
        read_row(source, element, limits, |at, values| {
            if at == list {
                for &value in values {
                    if value >= 0.0 && value.fract() == 0.0 && (value as usize) < vertices {
                        corners.push(value as u32);
                    } else {
                        failure = Some(value);
                    }
                }
            }
        })?;
        if let Some(value) = failure {
            return Err(ModelError::damaged(format!(
                "face {row} names vertex {value}, but the file has {vertices}"
            )));
        }
        if corners.len() < 3 {
            return Err(ModelError::damaged(format!(
                "face {row} has {} corners",
                corners.len()
            )));
        }
        limits.check_faces(triangles.len() + corners.len() - 2)?;
        if corners.len() > 3 {
            polygons.push((triangles.len() as u32, corners.len() as u32 - 2));
        }
        for at in 1..corners.len() - 1 {
            triangles.push([corners[0], corners[at], corners[at + 1]]);
        }
    }
    for (position, prop) in element.props.iter().enumerate() {
        if position != list {
            model.drop_feature(&format!("face property '{}'", prop.name()), rows as u64);
        }
    }
    model.polygons_triangulated += polygons.len() as u64;
    model.triangles = triangles;
    Ok(polygons)
}

pub(super) fn write(model: &Model, cancel: &Cancel) -> Result<Vec<u8>, ModelError> {
    use std::fmt::Write;
    let mut head = String::from("ply\nformat binary_little_endian 1.0\n");
    for line in model.header.iter().filter(|line| plain(line)) {
        let _ = writeln!(head, "comment {line}");
    }
    let _ = writeln!(head, "element vertex {}", model.positions.len());
    for axis in ["x", "y", "z"] {
        let _ = writeln!(head, "property float {axis}");
    }
    if model.normals.is_some() {
        for axis in ["nx", "ny", "nz"] {
            let _ = writeln!(head, "property float {axis}");
        }
    }
    if model.colors.is_some() {
        for channel in ["red", "green", "blue", "alpha"] {
            let _ = writeln!(head, "property uchar {channel}");
        }
    }
    let _ = writeln!(head, "element face {}", model.triangles.len());
    head.push_str("property list uchar int vertex_indices\nend_header\n");
    let mut out = head.into_bytes();
    for (index, position) in model.positions.iter().enumerate() {
        cancel.tick(index)?;
        for value in position {
            out.extend_from_slice(&value.to_le_bytes());
        }
        if let Some(normals) = &model.normals {
            for value in normals.get(index).unwrap_or(&[0.0; 3]) {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        if let Some(colors) = &model.colors {
            out.extend_from_slice(colors.get(index).unwrap_or(&[0, 0, 0, 255]));
        }
    }
    for (index, triangle) in model.triangles.iter().enumerate() {
        cancel.tick(index)?;
        out.push(3);
        for vertex in triangle {
            let index = i32::try_from(*vertex)
                .map_err(|_| ModelError::damaged(format!("vertex index {vertex} is too large")))?;
            out.extend_from_slice(&index.to_le_bytes());
        }
    }
    Ok(out)
}
