use super::error::ModelError;
use super::Range;
use crate::read::dimensions::group_digits;
use crate::read::guard::human_bytes;

pub const MAX_VERTICES: usize = 20_000_000;
pub const MAX_FACES: usize = 20_000_000;
pub const MAX_LINE_BYTES: usize = 64 * 1024;
pub const MAX_INPUT_BYTES: u64 = 1 << 30;
pub const MAX_MATERIALS: usize = 4_096;
pub const MAX_TEXTURES: usize = 1_024;
pub const MAX_SIBLING_BYTES: u64 = 256 << 20;
pub const MAX_HEADER_LINES: usize = 65_536;
pub const MAX_ELEMENTS: usize = 32;
pub const MAX_PROPERTIES: usize = 32;
pub const WORKING_COPIES: u64 = 4;
pub const MAX_OUTPUT_BYTES: u64 = 4 << 30;
pub const BYTES_PER_VERTEX: usize = size_of::<[f32; 3]>() * 3
    + size_of::<[f32; 2]>() * 2
    + size_of::<[u8; 4]>()
    + size_of::<(u32, u32)>()
    + 1
    + size_of::<((u32, u32, u32), u32)>()
    + 1;
pub const BYTES_PER_FACE: usize = size_of::<[(u32, u32, u32); 3]>()
    + size_of::<[u32; 3]>()
    + size_of::<[f32; 3]>()
    + size_of::<Range>();
pub(super) const CANCEL_INTERVAL: usize = 1 << 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelLimits {
    pub input_bytes: u64,
    pub vertices: usize,
    pub faces: usize,
    pub line_bytes: usize,
    pub materials: usize,
    pub textures: usize,
    pub sibling_bytes: u64,
    pub output_bytes: u64,
}

impl Default for ModelLimits {
    fn default() -> Self {
        Self {
            input_bytes: MAX_INPUT_BYTES,
            vertices: MAX_VERTICES,
            faces: MAX_FACES,
            line_bytes: MAX_LINE_BYTES,
            materials: MAX_MATERIALS,
            textures: MAX_TEXTURES,
            sibling_bytes: MAX_SIBLING_BYTES,
            output_bytes: MAX_OUTPUT_BYTES,
        }
    }
}

fn check_count(
    code: &'static str,
    what: &str,
    count: usize,
    limit: usize,
) -> Result<(), ModelError> {
    if count > limit {
        return Err(ModelError::refused(
            code,
            format!(
                "The model has {} {what}, above the {} Iqleb accepts.",
                group_digits(count as u64),
                group_digits(limit as u64)
            ),
        ));
    }
    Ok(())
}

impl ModelLimits {
    pub fn for_budget(budget: usize) -> Self {
        let share = budget / WORKING_COPIES as usize;
        Self {
            input_bytes: MAX_INPUT_BYTES.min(share as u64),
            vertices: MAX_VERTICES.min(share / BYTES_PER_VERTEX),
            faces: MAX_FACES.min(share / BYTES_PER_FACE),
            sibling_bytes: MAX_SIBLING_BYTES.min(share as u64),
            output_bytes: MAX_OUTPUT_BYTES.min(share as u64),
            ..Self::default()
        }
    }

    pub fn check_input(&self, bytes: u64) -> Result<(), ModelError> {
        if bytes > self.input_bytes {
            return Err(ModelError::refused(
                "model-input-bytes",
                format!(
                    "The model file is {}, above the {} Iqleb accepts.",
                    human_bytes(bytes),
                    human_bytes(self.input_bytes)
                ),
            ));
        }
        Ok(())
    }

    pub fn check_output(&self, bytes: u64) -> Result<(), ModelError> {
        if bytes > self.output_bytes {
            return Err(ModelError::refused(
                "model-output-bytes",
                format!(
                    "The converted file would be about {}, above the {} Iqleb writes.",
                    human_bytes(bytes),
                    human_bytes(self.output_bytes)
                ),
            ));
        }
        Ok(())
    }

    pub(super) fn check_vertices(&self, count: usize) -> Result<(), ModelError> {
        check_count("model-vertex-count", "vertices", count, self.vertices)
    }

    pub(super) fn check_faces(&self, count: usize) -> Result<(), ModelError> {
        check_count("model-face-count", "triangles", count, self.faces)
    }

    pub(super) fn check_line(&self, number: usize, bytes: usize) -> Result<(), ModelError> {
        if bytes > self.line_bytes {
            return Err(ModelError::refused(
                "model-line-length",
                format!(
                    "Line {} is {} bytes long, above the {} Iqleb accepts.",
                    group_digits(number as u64),
                    group_digits(bytes as u64),
                    group_digits(self.line_bytes as u64)
                ),
            ));
        }
        Ok(())
    }

    pub(super) fn check_materials(&self, count: usize) -> Result<(), ModelError> {
        check_count("model-material-count", "materials", count, self.materials)
    }

    pub(super) fn check_textures(&self, count: usize) -> Result<(), ModelError> {
        check_count("model-texture-count", "textures", count, self.textures)
    }

    pub fn check_sibling(&self, name: &str, bytes: u64) -> Result<(), ModelError> {
        if bytes > self.sibling_bytes {
            return Err(ModelError::refused(
                "model-sibling-bytes",
                format!(
                    "The material library '{name}' is {}, above the {} Iqleb accepts.",
                    human_bytes(bytes),
                    human_bytes(self.sibling_bytes)
                ),
            ));
        }
        Ok(())
    }
}

pub struct Cancel<'a>(Option<&'a dyn Fn() -> bool>);

impl<'a> Cancel<'a> {
    pub fn never() -> Self {
        Self(None)
    }

    pub fn when(check: &'a dyn Fn() -> bool) -> Self {
        Self(Some(check))
    }

    pub(super) fn tick(&self, index: usize) -> Result<(), ModelError> {
        match self.0 {
            Some(check) if index.is_multiple_of(CANCEL_INTERVAL) && check() => {
                Err(ModelError::Cancelled)
            }
            _ => Ok(()),
        }
    }
}
