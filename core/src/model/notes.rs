use std::collections::HashSet;
use std::sync::Arc;

use super::obj::{ZERO_NORMALS, ZERO_UVS};
use super::{stl, Model, ModelFormat};
use crate::note::{NoteDetail, NoteKind};
use crate::read::dimensions::group_digits;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteClass {
    Dropped,
    Representation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelNote {
    pub class: NoteClass,
    pub feature: String,
    pub count: u64,
}

impl ModelNote {
    fn dropped(feature: &str, count: usize) -> Self {
        Self {
            class: NoteClass::Dropped,
            feature: feature.to_owned(),
            count: count as u64,
        }
    }

    fn represented(feature: &str, count: usize) -> Self {
        Self {
            class: NoteClass::Representation,
            feature: feature.to_owned(),
            count: count as u64,
        }
    }

    pub fn code(&self) -> String {
        self.kind().code()
    }

    fn kind(&self) -> NoteKind {
        match self.class {
            NoteClass::Dropped => NoteKind::ModelFeaturesDropped,
            NoteClass::Representation => NoteKind::ModelRepresentationChanged,
        }
    }

    pub fn text(&self) -> String {
        let count = group_digits(self.count);
        match self.class {
            NoteClass::Dropped => format!("Left out {} ({count}).", self.feature),
            NoteClass::Representation => format!("Converted: {} ({count}).", self.feature),
        }
    }

    pub fn detail(&self) -> NoteDetail {
        NoteDetail {
            columns: vec![self.feature.clone()],
            count: Some(self.count),
            ..NoteDetail::new(self.kind())
        }
    }
}

fn named_ranges(model: &Model) -> usize {
    let mut pointers = HashSet::new();
    let mut names = HashSet::new();
    for name in model
        .ranges
        .iter()
        .flat_map(|range| [&range.object, &range.group])
        .flatten()
    {
        if pointers.insert(Arc::as_ptr(name).cast::<u8>()) {
            names.insert(&**name);
        }
    }
    names.len()
}

pub(crate) fn used_materials(model: &Model) -> HashSet<u32> {
    model
        .ranges
        .iter()
        .filter_map(|range| range.material)
        .collect()
}

fn referenced_vertices(model: &Model) -> usize {
    model
        .triangles
        .iter()
        .flatten()
        .collect::<HashSet<_>>()
        .len()
}

pub fn model_notes(model: &Model, target: ModelFormat) -> Vec<ModelNote> {
    let mut notes: Vec<ModelNote> = model
        .dropped
        .iter()
        .map(|(feature, count)| ModelNote::dropped(feature, *count as usize))
        .collect();
    if model.polygons_triangulated > 0 {
        notes.push(ModelNote::represented(
            "polygons triangulated",
            model.polygons_triangulated as usize,
        ));
    }
    for (feature, count) in &model.represented {
        let kept = match feature.as_str() {
            ZERO_UVS => target == ModelFormat::Obj,
            ZERO_NORMALS => target != ModelFormat::Stl,
            _ => true,
        };
        if kept {
            notes.push(ModelNote::represented(feature, *count as usize));
        }
    }
    let vertices = model.positions.len();
    let referenced = if target == ModelFormat::Stl {
        referenced_vertices(model)
    } else {
        vertices
    };
    let triangles = model.triangles.len();
    let unprintable = model.header.len() - stl::plain_header(model).len();
    let materials = used_materials(model);
    let textures = materials
        .iter()
        .filter_map(|&at| model.materials.get(at as usize))
        .filter(|material| material.texture.is_some())
        .count();
    let mut lose = |condition: bool, feature: &str, count: usize| {
        if condition && count > 0 {
            notes.push(ModelNote::dropped(feature, count));
        }
    };
    let facet_normals = model.facet_normals.is_some();
    let colours = model.colors.is_some();
    let uvs = model.uvs.is_some();
    match target {
        ModelFormat::Stl => {
            lose(true, "unreferenced vertices", vertices - referenced);
            lose(model.normals.is_some(), "vertex normals", vertices);
            lose(uvs, "texture coordinates", vertices);
            lose(colours, "vertex colours", vertices);
            lose(true, "groups and objects", named_ranges(model));
            lose(true, "materials", materials.len());
            lose(true, "texture references", textures);
            lose(true, "header lines with control characters", unprintable);
            lose(
                true,
                "header text beyond 80 bytes",
                stl::header_bytes(model).1,
            );
        }
        ModelFormat::Obj => {
            lose(facet_normals, "facet normals", triangles);
            lose(colours, "vertex colours", vertices);
            lose(true, "header text lines", model.header.len());
        }
        ModelFormat::Ply => {
            lose(true, "header lines with control characters", unprintable);
            lose(facet_normals, "facet normals", triangles);
            lose(uvs, "texture coordinates", vertices);
            lose(true, "groups and objects", named_ranges(model));
            lose(true, "materials", materials.len());
            lose(true, "texture references", textures);
        }
    }
    if target == ModelFormat::Stl {
        if referenced < triangles * 3 {
            notes.push(ModelNote::represented(
                "shared vertices written once per triangle",
                triangles * 3 - referenced,
            ));
        }
        if !facet_normals {
            notes.push(ModelNote::represented(
                "facet normals computed from vertex winding",
                triangles,
            ));
        }
    }
    notes
}
