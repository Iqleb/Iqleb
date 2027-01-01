use std::collections::HashSet;
use std::path::Path;

use serde::Serialize;

use super::Inspection;
use crate::cancel;
use crate::convert::resources::memory_share;
use crate::format::{Family, InputFormat};
use crate::model::{read_model, used_materials, Cancel, Model, ModelFormat, ModelLimits};
use crate::IqlebError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub struct ModelInspection {
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub triangles: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub vertices: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub objects: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub groups: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub materials: u64,
    pub has_normals: bool,
    pub has_texture_coordinates: bool,
    pub has_vertex_colours: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub material_library: Option<String>,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub polygons_triangulated: u64,
}

fn distinct<'a>(names: impl Iterator<Item = Option<&'a str>>) -> u64 {
    names.flatten().collect::<HashSet<_>>().len() as u64
}

impl ModelInspection {
    pub fn from_model(model: &Model) -> Self {
        Self {
            triangles: model.triangles.len() as u64,
            vertices: model.positions.len() as u64,
            objects: distinct(model.ranges.iter().map(|range| range.object.as_deref())),
            groups: distinct(model.ranges.iter().map(|range| range.group.as_deref())),
            materials: used_materials(model).len() as u64,
            has_normals: model.normals.is_some(),
            has_texture_coordinates: model.uvs.is_some(),
            has_vertex_colours: model.colors.is_some(),
            material_library: model.material_library.clone(),
            polygons_triangulated: model.polygons_triangulated,
        }
    }
}

pub(super) fn inspect_model_file(
    input: &Path,
    format: InputFormat,
) -> Result<Inspection, IqlebError> {
    let source = ModelFormat::from_input(format).ok_or(IqlebError::UnsupportedConversion {
        from: format,
        to: crate::format::OutputFormat::Stl,
    })?;
    let limits = ModelLimits::for_budget(memory_share());
    let bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    limits
        .check_input(bytes)
        .map_err(|e| e.into_iqleb(input, cancel::DECODE))?;
    let data = std::fs::read(input).map_err(|e| IqlebError::io(input, e))?;
    let model = read_model(source, &data, &limits, &Cancel::never())
        .map_err(|e| e.into_iqleb(input, cancel::DECODE))?;
    Ok(Inspection {
        model: Some(ModelInspection::from_model(&model)),
        ..Inspection::empty(format, Family::Model)
    })
}
