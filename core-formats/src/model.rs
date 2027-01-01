use crate::OutputFormat;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelKeeps {
    pub normals: bool,
    pub texture_coordinates: bool,
    pub vertex_colours: bool,
    pub groups: bool,
    pub materials: bool,
}

pub fn model_target_keeps(target: OutputFormat) -> Option<ModelKeeps> {
    let none = ModelKeeps {
        normals: false,
        texture_coordinates: false,
        vertex_colours: false,
        groups: false,
        materials: false,
    };
    match target {
        OutputFormat::Stl => Some(none),
        OutputFormat::Obj => Some(ModelKeeps {
            normals: true,
            texture_coordinates: true,
            groups: true,
            materials: true,
            ..none
        }),
        OutputFormat::Ply => Some(ModelKeeps {
            normals: true,
            vertex_colours: true,
            ..none
        }),
        _ => None,
    }
}

crate::matrix::matrix_row!(STL_ROW, [Stl], [Obj: Beta, Ply: Beta]);
crate::matrix::matrix_row!(OBJ_ROW, [Obj], [Stl: Beta, Ply: Beta]);
crate::matrix::matrix_row!(PLY_ROW, [Ply], [Stl: Beta, Obj: Beta]);
