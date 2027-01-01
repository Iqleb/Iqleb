mod error;
mod limits;
mod mtl;
mod notes;
mod obj;
mod ply;
mod polygon;
mod size;
mod stl;
mod text;

pub use error::{ModelError, Refusal};
pub use limits::{Cancel, ModelLimits, MAX_LINE_BYTES, MAX_OUTPUT_BYTES};
pub(crate) use limits::{MAX_FACES, MAX_SIBLING_BYTES, MAX_VERTICES};
pub use mtl::attach_material_library;
pub(crate) use notes::used_materials;
pub use notes::{model_notes, ModelNote, NoteClass};
pub use size::estimated_output_bytes;

use std::sync::Arc;

use crate::format::{InputFormat, OutputFormat};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelFormat {
    Stl,
    Obj,
    Ply,
}

impl ModelFormat {
    pub fn name(self) -> &'static str {
        match self {
            Self::Stl => "stl",
            Self::Obj => "obj",
            Self::Ply => "ply",
        }
    }

    pub fn from_input(format: InputFormat) -> Option<Self> {
        match format {
            InputFormat::Stl => Some(Self::Stl),
            InputFormat::Obj => Some(Self::Obj),
            InputFormat::Ply => Some(Self::Ply),
            _ => None,
        }
    }

    pub fn from_output(format: OutputFormat) -> Option<Self> {
        match format {
            OutputFormat::Stl => Some(Self::Stl),
            OutputFormat::Obj => Some(Self::Obj),
            OutputFormat::Ply => Some(Self::Ply),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Range {
    pub object: Option<Arc<str>>,
    pub group: Option<Arc<str>>,
    pub material: Option<u32>,
    pub first: u32,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub name: String,
    pub color: Option<[f32; 4]>,
    pub texture: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Model {
    pub header: Vec<String>,
    pub positions: Vec<[f32; 3]>,
    pub normals: Option<Vec<[f32; 3]>>,
    pub uvs: Option<Vec<[f32; 2]>>,
    pub colors: Option<Vec<[u8; 4]>>,
    pub triangles: Vec<[u32; 3]>,
    pub facet_normals: Option<Vec<[f32; 3]>>,
    pub ranges: Vec<Range>,
    pub materials: Vec<Material>,
    pub material_library: Option<String>,
    pub dropped: Vec<(String, u64)>,
    pub represented: Vec<(String, u64)>,
    pub polygons_triangulated: u64,
}

impl Model {
    pub(super) fn represent(&mut self, feature: &str, count: u64) {
        if count > 0 {
            self.represented.push((feature.to_owned(), count));
        }
    }

    pub(super) fn drop_feature(&mut self, feature: &str, count: u64) {
        if count == 0 {
            return;
        }
        match self.dropped.iter_mut().find(|(name, _)| name == feature) {
            Some((_, total)) => *total += count,
            None => self.dropped.push((feature.to_owned(), count)),
        }
    }
}

pub struct Written {
    pub bytes: Vec<u8>,
    pub material_library: Option<Vec<u8>>,
}

pub fn read_model(
    format: ModelFormat,
    data: &[u8],
    limits: &ModelLimits,
    cancel: &Cancel,
) -> Result<Model, ModelError> {
    let limits = &ModelLimits {
        vertices: limits.vertices.min(MAX_VERTICES),
        faces: limits.faces.min(MAX_FACES),
        ..*limits
    };
    limits.check_input(data.len() as u64)?;
    let model = match format {
        ModelFormat::Stl => stl::read(data, limits, cancel)?,
        ModelFormat::Obj => obj::read(data, limits, cancel)?,
        ModelFormat::Ply => ply::read(data, limits, cancel)?,
    };
    if model.triangles.is_empty() {
        return Err(ModelError::refused(
            "model-no-faces",
            "The model has no triangles or polygons, so there is no surface to convert.",
        ));
    }
    Ok(model)
}

pub fn write_model(
    model: &Model,
    format: ModelFormat,
    material_library_name: &str,
    cancel: &Cancel,
) -> Result<Written, ModelError> {
    match format {
        ModelFormat::Stl => stl::write(model, cancel).map(|bytes| Written {
            bytes,
            material_library: None,
        }),
        ModelFormat::Obj => obj::write(model, material_library_name, cancel),
        ModelFormat::Ply => ply::write(model, cancel).map(|bytes| Written {
            bytes,
            material_library: None,
        }),
    }
}
