use super::error::ModelError;
use super::limits::{Cancel, ModelLimits, MAX_FACES, MAX_VERTICES};
use super::text::{clip, finite_all, float, narrowed, plain, raw_lines, utf8, BOM, NARROWED};
use super::Model;

const HEADER_BYTES: usize = 80;
const TRIANGLE_BYTES: usize = 50;
const BODY_OFFSET: usize = 84;
const ASCII_PROBE_BYTES: usize = 1024;

pub(super) fn read(
    data: &[u8],
    limits: &ModelLimits,
    cancel: &Cancel,
) -> Result<Model, ModelError> {
    let declared = data
        .get(HEADER_BYTES..BODY_OFFSET)
        .map(|bytes| u64::from(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])));
    let text = data.strip_prefix(BOM).unwrap_or(data);
    let ascii = text.starts_with(b"solid") && has_ascii_keyword(text);
    if let Some(count) = declared {
        let expected = BODY_OFFSET as u64 + count * TRIANGLE_BYTES as u64;
        if expected == data.len() as u64 {
            return read_binary(data, count as usize, limits, cancel);
        }
        if !ascii {
            return Err(ModelError::refused(
                "model-stl-size",
                format!(
                    "The STL header declares {count} triangles, which needs {expected} bytes, but the file has {}.",
                    data.len()
                ),
            ));
        }
    }
    if ascii {
        return read_ascii(trim_nul(text), limits, cancel);
    }
    Err(ModelError::damaged(
        "it is neither a binary STL nor an ASCII STL starting with 'solid'",
    ))
}

fn has_ascii_keyword(text: &[u8]) -> bool {
    let head = &text[..text.len().min(ASCII_PROBE_BYTES)];
    [&b"facet"[..], b"endsolid"]
        .iter()
        .any(|word| head.windows(word.len()).any(|window| window == *word))
}

fn read_binary(
    data: &[u8],
    count: usize,
    limits: &ModelLimits,
    cancel: &Cancel,
) -> Result<Model, ModelError> {
    limits.check_faces(count)?;
    limits.check_vertices(count.saturating_mul(3))?;
    let mut model = Model::default();
    let text = trim_nul(&data[..HEADER_BYTES]);
    if !text.is_empty() {
        match std::str::from_utf8(text) {
            Ok(text) if !text.chars().any(char::is_control) => model.header.push(text.to_owned()),
            _ => model.drop_feature("header bytes that are not text", 1),
        }
    }
    let mut positions = Vec::with_capacity((count * 3).min(MAX_VERTICES));
    let mut triangles = Vec::with_capacity(count.min(MAX_FACES));
    let mut normals = Vec::with_capacity(count.min(MAX_FACES));
    let mut attributes = 0u64;
    let mut any_normal = false;
    for (index, record) in data[BODY_OFFSET..]
        .as_chunks::<TRIANGLE_BYTES>()
        .0
        .iter()
        .enumerate()
    {
        cancel.tick(index)?;
        let value = |offset: usize| {
            f32::from_le_bytes([
                record[offset],
                record[offset + 1],
                record[offset + 2],
                record[offset + 3],
            ])
        };
        let normal = finite_all([value(0), value(4), value(8)], "facet normal", index)?;
        any_normal |= normal != [0.0; 3];
        normals.push(normal);
        for corner in 0..3 {
            let at = 12 + corner * 12;
            let vertex = finite_all(
                [value(at), value(at + 4), value(at + 8)],
                "vertex coordinate",
                positions.len(),
            )?;
            positions.push(vertex);
        }
        let base = (index * 3) as u32;
        triangles.push([base, base + 1, base + 2]);
        attributes += u64::from(record[48] != 0 || record[49] != 0);
    }
    model.drop_feature("attribute bytes", attributes);
    model.positions = positions;
    model.triangles = triangles;
    model.facet_normals = any_normal.then_some(normals);
    Ok(model)
}

fn trim_nul(text: &[u8]) -> &[u8] {
    let end = text
        .iter()
        .rposition(|&byte| byte != 0)
        .map_or(0, |at| at + 1);
    text[..end].trim_ascii_end()
}

struct Tokens<I>(I);

impl<'a, I: Iterator<Item = (usize, &'a str)>> Tokens<I> {
    fn next(&mut self, expected: &str) -> Result<(usize, &'a str), ModelError> {
        self.0
            .next()
            .ok_or_else(|| ModelError::damaged(format!("it ends before {expected}")))
    }

    fn expect(&mut self, word: &str) -> Result<(), ModelError> {
        let (number, token) = self.next(&format!("'{word}'"))?;
        if token == word {
            Ok(())
        } else {
            Err(ModelError::damaged(format!(
                "line {number}: expected '{word}', found '{}'",
                clip(token)
            )))
        }
    }

    fn triple(&mut self) -> Result<([f32; 3], [&'a str; 3]), ModelError> {
        let mut numbers = [0.0f32; 3];
        let mut texts = [""; 3];
        for (slot, text) in numbers.iter_mut().zip(&mut texts) {
            let (number, token) = self.next("a number")?;
            *slot = float(token, number)?;
            *text = token;
        }
        Ok((numbers, texts))
    }
}

fn multiple_solids() -> ModelError {
    ModelError::refused(
        "model-stl-multiple-solids",
        "The STL file holds more than one solid; Iqleb converts one solid per file.",
    )
}

fn read_ascii(data: &[u8], limits: &ModelLimits, cancel: &Cancel) -> Result<Model, ModelError> {
    for item in raw_lines(data, limits) {
        let (number, raw) = item?;
        utf8(raw, number)?;
    }
    let text = std::str::from_utf8(data)
        .map_err(|_| ModelError::damaged("the ASCII STL is not valid UTF-8 text"))?;
    let mut rows = text.lines().enumerate();
    let mut model = Model::default();
    let name = rows.next().map_or("", |(_, line)| {
        line.trim().strip_prefix("solid").unwrap_or("").trim()
    });
    if !name.is_empty() {
        if plain(name) {
            model.header.push(name.to_owned());
        } else {
            model.drop_feature("header bytes that are not text", 1);
        }
    }
    let mut tokens = Tokens(rows.flat_map(|(index, line)| {
        line.split_ascii_whitespace()
            .map(move |token| (index + 1, token))
    }));
    let mut normals = Vec::new();
    let mut any_normal = false;
    let mut positions = Vec::new();
    let mut triangles = Vec::new();
    let end_line = loop {
        let (number, keyword) = tokens.next("'endsolid'")?;
        match keyword {
            "endsolid" => break number,
            "solid" => return Err(multiple_solids()),
            "facet" => {}
            other => {
                return Err(ModelError::damaged(format!(
                    "line {number}: expected 'facet', found '{}'",
                    clip(other)
                )))
            }
        }
        let index = triangles.len();
        cancel.tick(index)?;
        tokens.expect("normal")?;
        let normal = finite_all(tokens.triple()?.0, "facet normal", index)?;
        any_normal |= normal != [0.0; 3];
        normals.push(normal);
        tokens.expect("outer")?;
        tokens.expect("loop")?;
        for _ in 0..3 {
            tokens.expect("vertex")?;
            limits.check_vertices(positions.len() + 1)?;
            let (vertex, texts) = tokens.triple()?;
            model.drop_feature(NARROWED, narrowed(&texts, vertex));
            positions.push(finite_all(vertex, "vertex coordinate", positions.len())?);
        }
        tokens.expect("endloop")?;
        tokens.expect("endfacet")?;
        limits.check_faces(index + 1)?;
        let base = (index * 3) as u32;
        triangles.push([base, base + 1, base + 2]);
    };
    let mut trailing = 0u64;
    let mut last = end_line;
    let mut named_solid = false;
    let mut name_parts = Some(name.split_ascii_whitespace());
    for (number, token) in tokens.0 {
        let solid = token.eq_ignore_ascii_case("solid");
        if number == end_line {
            let part = name_parts.as_mut().and_then(Iterator::next);
            named_solid |= solid
                || part
                    .and_then(|prefix| token.strip_prefix(prefix))
                    .is_some_and(|suffix| suffix.eq_ignore_ascii_case("solid"));
            if part == Some(token) {
                continue;
            }
            name_parts = None;
        } else if solid && (token == "solid" || number != last) {
            return Err(multiple_solids());
        } else {
            named_solid |= solid;
        }
        if named_solid
            && (token.eq_ignore_ascii_case("facet") || token.eq_ignore_ascii_case("endsolid"))
        {
            return Err(multiple_solids());
        }
        if number != last {
            trailing += 1;
            last = number;
        }
    }
    model.drop_feature("data after endsolid", trailing);
    model.positions = positions;
    model.triangles = triangles;
    model.facet_normals = any_normal.then_some(normals);
    Ok(model)
}

pub(super) fn plain_header(model: &Model) -> Vec<&str> {
    model
        .header
        .iter()
        .map(String::as_str)
        .filter(|line| plain(line))
        .collect()
}

pub(super) fn header_bytes(model: &Model) -> (Vec<u8>, usize) {
    let mut text = plain_header(model).join(" ");
    if text.starts_with("solid") {
        text.insert(0, ' ');
    }
    let mut end = text.len().min(HEADER_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut bytes = text.as_bytes()[..end].to_vec();
    let excess = text.len() - end;
    bytes.resize(HEADER_BYTES, 0);
    (bytes, excess)
}

pub(super) fn computed_normal(corners: [[f32; 3]; 3]) -> [f32; 3] {
    let [a, b, c] = corners.map(|corner| corner.map(f64::from));
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let cross = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
    if length > 0.0 && length.is_finite() {
        cross.map(|component| (component / length) as f32)
    } else {
        [0.0; 3]
    }
}

pub(super) fn write(model: &Model, cancel: &Cancel) -> Result<Vec<u8>, ModelError> {
    let missing = || ModelError::damaged("a triangle references a vertex the model does not have");
    let (header, _) = header_bytes(model);
    let mut out = Vec::with_capacity(
        (BODY_OFFSET + model.triangles.len() * TRIANGLE_BYTES).min(MAX_FACES * TRIANGLE_BYTES),
    );
    out.extend_from_slice(&header);
    out.extend_from_slice(&(model.triangles.len() as u32).to_le_bytes());
    for (index, triangle) in model.triangles.iter().enumerate() {
        cancel.tick(index)?;
        let mut corners = [[0.0f32; 3]; 3];
        for (slot, vertex) in corners.iter_mut().zip(triangle) {
            *slot = *model.positions.get(*vertex as usize).ok_or_else(missing)?;
        }
        let normal = match &model.facet_normals {
            Some(normals) => normals.get(index).copied().ok_or_else(missing)?,
            None => computed_normal(corners),
        };
        for value in normal.iter().chain(corners.iter().flatten()) {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&[0, 0]);
    }
    Ok(out)
}
