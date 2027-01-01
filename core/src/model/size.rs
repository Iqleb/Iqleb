use super::{Model, ModelFormat};

const OBJ_NUMBER: u64 = 48;
const OBJ_VERTEX_LINE: u64 = 3 * OBJ_NUMBER + 5;
const OBJ_UV_LINE: u64 = 2 * OBJ_NUMBER + 5;
const OBJ_INDEX: u64 = 10;
const NAME_LINES: u64 = 30;
const SMALL_HEADER: u64 = 512;

fn names(model: &Model) -> u64 {
    let range_names = model.ranges.iter().map(|range| {
        let length = |name: &Option<std::sync::Arc<str>>| name.as_deref().map_or(0, str::len);
        let material = range
            .material
            .and_then(|at| model.materials.get(at as usize))
            .map_or(0, |found| found.name.len());
        (length(&range.object) + length(&range.group) + material) as u64 + NAME_LINES
    });
    let material_names = model.materials.iter().map(|material| {
        (material.name.len() + material.texture.as_deref().map_or(0, str::len)) as u64
            + NAME_LINES
            + 64
    });
    range_names.chain(material_names).sum()
}

pub fn estimated_output_bytes(model: &Model, format: ModelFormat) -> u64 {
    let vertices = model.positions.len() as u64;
    let triangles = model.triangles.len() as u64;
    match format {
        ModelFormat::Stl => 84 + 50 * triangles,
        ModelFormat::Ply => {
            let header: u64 = model.header.iter().map(|line| line.len() as u64 + 9).sum();
            let normals = if model.normals.is_some() { 12 } else { 0 };
            let colours = if model.colors.is_some() { 4 } else { 0 };
            SMALL_HEADER + header + vertices * (12 + normals + colours) + triangles * 13
        }
        ModelFormat::Obj => {
            let uvs = model.uvs.as_ref().map_or(0, Vec::len) as u64;
            let normals = model.normals.as_ref().map_or(0, Vec::len) as u64;
            let parts = 1 + u64::from(model.uvs.is_some()) + u64::from(model.normals.is_some());
            let corner = parts * OBJ_INDEX + (parts - 1) + 1;
            SMALL_HEADER
                + vertices * OBJ_VERTEX_LINE
                + uvs * OBJ_UV_LINE
                + normals * OBJ_VERTEX_LINE
                + triangles * (3 * corner + 3)
                + names(model)
        }
    }
}
