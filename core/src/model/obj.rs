use std::collections::HashMap;
use std::sync::Arc;

use super::error::ModelError;
use super::limits::{Cancel, ModelLimits, MAX_FACES, MAX_LINE_BYTES, MAX_VERTICES};
use super::polygon::{fan_start, INEXACT};
use super::text::{clip, finite_all, float, narrowed, plain, raw_lines, utf8, NARROWED};
use super::{Material, Model, Range, Written};

pub(super) const ZERO_UVS: &str = "unreferenced vertices given zero texture coordinates";
pub(super) const ZERO_NORMALS: &str = "unreferenced vertices given zero normals";

const NONE: u32 = u32::MAX;

struct State {
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    normals: Vec<[f32; 3]>,
    corners: Vec<[(u32, u32, u32); 3]>,
    model: Model,
    object: Option<Arc<str>>,
    group: Option<Arc<str>>,
    material: Option<u32>,
    material_ids: HashMap<String, u32>,
    smoothing: u64,
    inexact: u64,
}

fn rest(line: &str) -> Option<String> {
    let name = line
        .split_once(char::is_whitespace)
        .map_or("", |(_, rest)| rest.trim());
    (!name.is_empty()).then(|| name.to_owned())
}

fn name(model: &mut Model, line: &str) -> Option<String> {
    let found = rest(line)?;
    if plain(&found) {
        Some(found)
    } else {
        model.drop_feature("names with control characters", 1);
        None
    }
}

fn keep_or_replace(current: &mut Option<Arc<str>>, found: Option<String>) {
    if current.as_deref() != found.as_deref() {
        *current = found.map(Arc::from);
    }
}

fn resolve(token: &str, count: usize, line: usize, what: &str) -> Result<u32, ModelError> {
    let bad = || {
        ModelError::damaged(format!(
            "line {line}: the face names {what} '{}', which does not exist yet",
            clip(token)
        ))
    };
    let value: i64 = token.parse().map_err(|_| bad())?;
    let index = if value < 0 {
        count as i64 + value
    } else {
        value - 1
    };
    if index < 0 || index >= count as i64 {
        return Err(bad());
    }
    Ok(index as u32)
}

pub(super) fn read(
    data: &[u8],
    limits: &ModelLimits,
    cancel: &Cancel,
) -> Result<Model, ModelError> {
    let mut state = State {
        positions: Vec::new(),
        uvs: Vec::new(),
        normals: Vec::new(),
        corners: Vec::new(),
        model: Model::default(),
        object: None,
        group: None,
        material: None,
        material_ids: HashMap::new(),
        smoothing: 0,
        inexact: 0,
    };
    for item in raw_lines(data, limits) {
        let (number, raw) = item?;
        cancel.tick(number)?;
        if raw.trim_ascii_start().starts_with(b"#") {
            continue;
        }
        let line = utf8(raw, number)?.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut words = line.split_ascii_whitespace();
        let keyword = words.next().unwrap_or("");
        let values: Vec<&str> = words.collect();
        statement(&mut state, keyword, line, &values, number, limits)?;
    }
    finish(state, limits, cancel)
}

fn numbers(values: &[&str], line: usize) -> Result<Vec<f32>, ModelError> {
    values.iter().map(|token| float(token, line)).collect()
}

fn statement(
    state: &mut State,
    keyword: &str,
    line: &str,
    values: &[&str],
    number: usize,
    limits: &ModelLimits,
) -> Result<(), ModelError> {
    match keyword {
        "v" => {
            let n = numbers(values, number)?;
            if n.len() < 3 || n.len() == 5 || n.len() > 7 {
                return Err(ModelError::damaged(format!(
                    "line {number}: a vertex has {} values",
                    n.len()
                )));
            }
            limits.check_vertices(state.positions.len() + 1)?;
            let at = state.positions.len();
            let position = [n[0], n[1], n[2]];
            state
                .model
                .drop_feature(NARROWED, narrowed(values, position));
            state
                .positions
                .push(finite_all(position, "vertex coordinate", at)?);
            match n.len() {
                4 => state.model.drop_feature("vertex weights", 1),
                6 | 7 => state.model.drop_feature("vertex colours", 1),
                _ => {}
            }
        }
        "vt" => {
            let n = numbers(values, number)?;
            if n.is_empty() || n.len() > 3 {
                return Err(ModelError::damaged(format!(
                    "line {number}: a texture coordinate has {} values",
                    n.len()
                )));
            }
            let at = state.uvs.len();
            limits.check_vertices(at + 1)?;
            state.uvs.push(finite_all(
                [n[0], *n.get(1).unwrap_or(&0.0)],
                "texture coordinate",
                at,
            )?);
        }
        "vn" => {
            let n = numbers(values, number)?;
            if n.len() != 3 {
                return Err(ModelError::damaged(format!(
                    "line {number}: a normal has {} values",
                    n.len()
                )));
            }
            let at = state.normals.len();
            limits.check_vertices(at + 1)?;
            state
                .normals
                .push(finite_all([n[0], n[1], n[2]], "vertex normal", at)?);
        }
        "f" => face(state, values, number, limits)?,
        "o" => keep_or_replace(&mut state.object, name(&mut state.model, line)),
        "g" => keep_or_replace(&mut state.group, name(&mut state.model, line)),
        "usemtl" => {
            state.material = match name(&mut state.model, line) {
                Some(name) => Some(material_index(state, name, limits)?),
                None => None,
            }
        }
        "mtllib" => {
            if let Some(library) = name(&mut state.model, line) {
                if state.model.material_library.is_none() {
                    state.model.material_library = Some(library);
                } else {
                    state.model.drop_feature("additional material libraries", 1);
                }
            }
        }
        "s" => {
            if !matches!(values.first(), None | Some(&"off") | Some(&"0")) {
                state.smoothing += 1;
            }
        }
        "l" => state.model.drop_feature("line elements", 1),
        "p" => state.model.drop_feature("point elements", 1),
        _ => state.model.drop_feature("unsupported statements", 1),
    }
    Ok(())
}

fn material_index(
    state: &mut State,
    name: String,
    limits: &ModelLimits,
) -> Result<u32, ModelError> {
    if let Some(&at) = state.material_ids.get(&name) {
        return Ok(at);
    }
    let model = &mut state.model;
    limits.check_materials(model.materials.len() + 1)?;
    let at = model.materials.len() as u32;
    state.material_ids.insert(name.clone(), at);
    model.materials.push(Material {
        name,
        color: None,
        texture: None,
    });
    Ok(at)
}

fn face(
    state: &mut State,
    values: &[&str],
    number: usize,
    limits: &ModelLimits,
) -> Result<(), ModelError> {
    if values.len() < 3 {
        return Err(ModelError::damaged(format!(
            "line {number}: a face has {} corners",
            values.len()
        )));
    }
    let mut corners = Vec::with_capacity(values.len().min(MAX_LINE_BYTES));
    for token in values {
        let mut parts = token.split('/');
        let vertex = resolve(
            parts.next().unwrap_or(""),
            state.positions.len(),
            number,
            "vertex",
        )?;
        let uv = match parts.next() {
            Some(part) if !part.is_empty() => {
                resolve(part, state.uvs.len(), number, "texture coordinate")?
            }
            _ => NONE,
        };
        let normal = match parts.next() {
            Some(part) if !part.is_empty() => resolve(part, state.normals.len(), number, "normal")?,
            _ => NONE,
        };
        if parts.next().is_some() {
            return Err(ModelError::damaged(format!(
                "line {number}: a face corner has more than three parts"
            )));
        }
        corners.push((vertex, uv, normal));
    }
    if corners.len() > 3 {
        state.model.polygons_triangulated += 1;
        match fan_start(corners.len(), |at| state.positions[corners[at].0 as usize]) {
            Some(start) => corners.rotate_left(start),
            None => state.inexact += 1,
        }
    }
    limits.check_faces(state.corners.len() + corners.len() - 2)?;
    let spec_matches = state.model.ranges.last().is_some_and(|range| {
        range.object == state.object
            && range.group == state.group
            && range.material == state.material
    });
    if !spec_matches {
        state.model.ranges.push(Range {
            object: state.object.clone(),
            group: state.group.clone(),
            material: state.material,
            first: state.corners.len() as u32,
            count: 0,
        });
    }
    let range = state
        .model
        .ranges
        .last_mut()
        .expect("a range was just pushed");
    range.count += corners.len() as u32 - 2;
    for at in 1..corners.len() - 1 {
        state
            .corners
            .push([corners[0], corners[at], corners[at + 1]]);
    }
    Ok(())
}

fn finish(mut state: State, limits: &ModelLimits, cancel: &Cancel) -> Result<Model, ModelError> {
    state
        .model
        .drop_feature("smoothing groups", state.smoothing);
    state.model.represent(INEXACT, state.inexact);
    let vertex_count = state.positions.len();
    let mut positions = std::mem::take(&mut state.positions);
    let mut owner: Vec<(u32, u32)> = vec![(NONE, NONE); vertex_count.min(MAX_VERTICES)];
    let mut claimed = vec![false; vertex_count.min(MAX_VERTICES)];
    let mut split: HashMap<(u32, u32, u32), u32> = HashMap::new();
    let mut triangles = Vec::with_capacity(state.corners.len().min(MAX_FACES));
    for (index, corners) in state.corners.iter().enumerate() {
        cancel.tick(index)?;
        let mut triangle = [0u32; 3];
        for (slot, &(vertex, uv, normal)) in triangle.iter_mut().zip(corners) {
            let at = vertex as usize;
            *slot = if !claimed[at] {
                claimed[at] = true;
                owner[at] = (uv, normal);
                vertex
            } else if owner[at] == (uv, normal) {
                vertex
            } else if let Some(&found) = split.get(&(vertex, uv, normal)) {
                found
            } else {
                limits.check_vertices(positions.len() + 1)?;
                let created = positions.len() as u32;
                positions.push(positions[at]);
                owner.push((uv, normal));
                split.insert((vertex, uv, normal), created);
                created
            };
        }
        triangles.push(triangle);
    }
    let all_corners = |select: fn(&(u32, u32, u32)) -> u32| {
        state
            .corners
            .iter()
            .flatten()
            .all(|corner| select(corner) != NONE)
    };
    let mut model = state.model;
    let orphans = claimed.iter().filter(|claimed| !**claimed).count() as u64;
    if all_corners(|c| c.1) && !state.uvs.is_empty() {
        model.represent(ZERO_UVS, orphans);
        model.uvs = Some(
            owner
                .iter()
                .map(|&(uv, _)| state.uvs.get(uv as usize).copied().unwrap_or([0.0; 2]))
                .collect(),
        );
    } else {
        model.drop_feature("texture coordinates", state.uvs.len() as u64);
    }
    if all_corners(|c| c.2) && !state.normals.is_empty() {
        model.represent(ZERO_NORMALS, orphans);
        model.normals = Some(
            owner
                .iter()
                .map(|&(_, normal)| {
                    state
                        .normals
                        .get(normal as usize)
                        .copied()
                        .unwrap_or([0.0; 3])
                })
                .collect(),
        );
    } else {
        model.drop_feature("vertex normals", state.normals.len() as u64);
    }
    model.positions = positions;
    model.triangles = triangles;
    Ok(model)
}

fn corner(model: &Model, index: u32) -> String {
    let at = index + 1;
    match (model.uvs.is_some(), model.normals.is_some()) {
        (true, true) => format!("{at}/{at}/{at}"),
        (true, false) => format!("{at}/{at}"),
        (false, true) => format!("{at}//{at}"),
        (false, false) => at.to_string(),
    }
}

pub(super) fn write(
    model: &Model,
    material_library_name: &str,
    cancel: &Cancel,
) -> Result<Written, ModelError> {
    use std::fmt::Write;
    let mut out = String::new();
    let uses_materials = !model.materials.is_empty();
    if uses_materials && plain(material_library_name) {
        let _ = writeln!(out, "mtllib {material_library_name}");
    }
    for (index, p) in model.positions.iter().enumerate() {
        cancel.tick(index)?;
        let _ = writeln!(out, "v {} {} {}", p[0], p[1], p[2]);
    }
    for uv in model.uvs.iter().flatten() {
        let _ = writeln!(out, "vt {} {}", uv[0], uv[1]);
    }
    for n in model.normals.iter().flatten() {
        let _ = writeln!(out, "vn {} {} {}", n[0], n[1], n[2]);
    }
    let whole = [Range {
        object: None,
        group: None,
        material: None,
        first: 0,
        count: model.triangles.len() as u32,
    }];
    let covers = model.ranges.iter().try_fold(0u32, |next, range| {
        (range.first == next).then(|| next + range.count)
    }) == Some(model.triangles.len() as u32);
    let ranges = if model.ranges.is_empty() || !covers {
        &whole[..]
    } else {
        &model.ranges[..]
    };
    let (mut object, mut group, mut material): (Option<&str>, Option<&str>, Option<&str>) =
        (None, None, None);
    for range in ranges {
        let wanted = range.object.as_deref().filter(|name| plain(name));
        if wanted != object {
            if let Some(found) = wanted {
                let _ = writeln!(out, "o {found}");
            }
            object = wanted;
        }
        let wanted = range.group.as_deref().filter(|name| plain(name));
        if wanted != group {
            if let Some(found) = wanted {
                let _ = writeln!(out, "g {found}");
            }
            group = wanted;
        }
        let wanted = range
            .material
            .and_then(|at| model.materials.get(at as usize))
            .map(|found| found.name.as_str())
            .filter(|name| plain(name));
        if wanted != material {
            if let Some(found) = wanted {
                let _ = writeln!(out, "usemtl {found}");
            }
            material = wanted;
        }
        let start = range.first as usize;
        let end = start + range.count as usize;
        for (index, triangle) in model
            .triangles
            .get(start..end)
            .unwrap_or(&[])
            .iter()
            .enumerate()
        {
            cancel.tick(index)?;
            let _ = writeln!(
                out,
                "f {} {} {}",
                corner(model, triangle[0]),
                corner(model, triangle[1]),
                corner(model, triangle[2])
            );
        }
    }
    Ok(Written {
        bytes: out.into_bytes(),
        material_library: uses_materials.then(|| super::mtl::write(model).into_bytes()),
    })
}
