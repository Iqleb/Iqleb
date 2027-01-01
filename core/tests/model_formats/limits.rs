use iqleb_core::model::ModelFormat::{Obj, Ply, Stl};
use iqleb_core::model::ModelLimits;

use super::support::{ply_binary, stl_binary, try_read};

const N: usize = 4;

fn small() -> ModelLimits {
    ModelLimits {
        vertices: 3 * N,
        faces: N,
        ..ModelLimits::default()
    }
}

fn obj_with_faces(faces: usize) -> Vec<u8> {
    let mut text = String::from("v 0 0 0\nv 1 0 0\nv 0 1 0\n");
    for _ in 0..faces {
        text += "f 1 2 3\n";
    }
    text.into_bytes()
}

fn obj_with_vertices(vertices: usize) -> Vec<u8> {
    let mut text = String::new();
    for i in 0..vertices {
        text += &format!("v {i} 0 0\n");
    }
    text += "f 1 2 3\n";
    text.into_bytes()
}

#[test]
fn faces_at_n_pass_n_plus_one_and_eight_n_are_refused() {
    let limits = small();
    for format_bytes in [obj_with_faces(N), stl_binary(N as u32, N)] {
        let format = if format_bytes.starts_with(b"v") {
            Obj
        } else {
            Stl
        };
        assert!(try_read(format, &format_bytes, &limits).is_ok());
    }
    assert_eq!(
        try_read(Obj, &obj_with_faces(N + 1), &limits).unwrap_err(),
        "model-face-count"
    );
    assert_eq!(
        try_read(Obj, &obj_with_faces(8 * N), &limits).unwrap_err(),
        "model-face-count"
    );
    assert_eq!(
        try_read(Stl, &stl_binary(N as u32 + 1, N + 1), &limits).unwrap_err(),
        "model-face-count"
    );
    assert_eq!(
        try_read(Stl, &stl_binary(8 * N as u32, 8 * N), &limits).unwrap_err(),
        "model-face-count"
    );
}

#[test]
fn vertices_at_n_pass_n_plus_one_and_eight_n_are_refused() {
    let limits = ModelLimits {
        vertices: N,
        faces: 100,
        ..ModelLimits::default()
    };
    assert!(try_read(Obj, &obj_with_vertices(N), &limits).is_ok());
    assert_eq!(
        try_read(Obj, &obj_with_vertices(N + 1), &limits).unwrap_err(),
        "model-vertex-count"
    );
    assert_eq!(
        try_read(Obj, &obj_with_vertices(8 * N), &limits).unwrap_err(),
        "model-vertex-count"
    );
    let ply = |count: usize| {
        let mut body = Vec::new();
        for i in 0..count {
            for value in [i as f32, 0.0, 0.0] {
                body.extend_from_slice(&value.to_le_bytes());
            }
        }
        ply_binary(count as u32, 0, &body)
    };
    assert_eq!(
        try_read(Ply, &ply(N + 1), &limits).unwrap_err(),
        "model-vertex-count"
    );
    assert_eq!(
        try_read(Ply, &ply(8 * N), &limits).unwrap_err(),
        "model-vertex-count"
    );
    assert_eq!(
        try_read(Ply, &ply(N), &limits).unwrap_err(),
        "model-no-faces"
    );
}

#[test]
fn the_obj_split_for_attributes_is_bounded_by_the_vertex_limit() {
    let text = "v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nf 1/1 2/2 3/3\nf 1/2 2/3 3/1\nf 1/3 2/1 3/2\n";
    let at = ModelLimits {
        vertices: 9,
        ..ModelLimits::default()
    };
    assert!(try_read(Obj, text.as_bytes(), &at).is_ok());
    let over = ModelLimits {
        vertices: 8,
        ..ModelLimits::default()
    };
    assert_eq!(
        try_read(Obj, text.as_bytes(), &over).unwrap_err(),
        "model-vertex-count"
    );
}

#[test]
fn line_length_at_the_limit_passes_and_one_more_is_refused() {
    let limits = ModelLimits {
        line_bytes: 64,
        ..ModelLimits::default()
    };
    let line = |n: usize| {
        format!(
            "# {}\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n",
            "x".repeat(n - 2)
        )
    };
    assert!(try_read(Obj, line(64).as_bytes(), &limits).is_ok());
    assert_eq!(
        try_read(Obj, line(65).as_bytes(), &limits).unwrap_err(),
        "model-line-length"
    );
    assert_eq!(
        try_read(Obj, line(8 * 64).as_bytes(), &limits).unwrap_err(),
        "model-line-length"
    );
    let ply = |n: usize| {
        format!(
            "ply\nformat ascii 1.0\ncomment {}\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n",
            "x".repeat(n - 8)
        )
    };
    assert!(try_read(Ply, ply(64).as_bytes(), &limits).is_ok());
    assert_eq!(
        try_read(Ply, ply(65).as_bytes(), &limits).unwrap_err(),
        "model-line-length"
    );
    let stl = |n: usize| {
        format!("solid {}\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid\n", "x".repeat(n - 6))
    };
    assert!(try_read(Stl, stl(64).as_bytes(), &limits).is_ok());
    assert_eq!(
        try_read(Stl, stl(65).as_bytes(), &limits).unwrap_err(),
        "model-line-length"
    );
}

#[test]
fn the_input_size_limit_applies_before_parsing() {
    let bytes = obj_with_faces(1);
    let at = ModelLimits {
        input_bytes: bytes.len() as u64,
        ..ModelLimits::default()
    };
    assert!(try_read(Obj, &bytes, &at).is_ok());
    let under = ModelLimits {
        input_bytes: bytes.len() as u64 - 1,
        ..ModelLimits::default()
    };
    assert_eq!(
        try_read(Obj, &bytes, &under).unwrap_err(),
        "model-input-bytes"
    );
}

#[test]
fn binary_stl_counts_must_match_the_file_size_exactly() {
    let limits = ModelLimits::default();
    assert!(try_read(Stl, &stl_binary(2, 2), &limits).is_ok());
    for declared in [1, 3, 16, u32::MAX] {
        assert_eq!(
            try_read(Stl, &stl_binary(declared, 2), &limits).unwrap_err(),
            "model-stl-size",
            "{declared}"
        );
    }
    let mut longer = stl_binary(2, 2);
    longer.push(0);
    assert_eq!(
        try_read(Stl, &longer, &limits).unwrap_err(),
        "model-stl-size"
    );
}

#[test]
fn binary_ply_counts_are_checked_against_the_file_before_allocating() {
    let limits = ModelLimits::default();
    for (vertices, faces) in [(1u32 << 24, 0u32), (u32::MAX, 0), (3, u32::MAX)] {
        let body = [0u8; 36];
        let error = try_read(Ply, &ply_binary(vertices, faces, &body), &limits).unwrap_err();
        assert!(
            error == "model-ply-count"
                || error == "model-vertex-count"
                || error == "model-face-count",
            "{error}"
        );
    }
    let mut body = Vec::new();
    for value in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        body.extend_from_slice(&value.to_le_bytes());
    }
    body.extend_from_slice(&[255, 0, 0, 0, 0]);
    let error = try_read(Ply, &ply_binary(3, 1, &body), &limits).unwrap_err();
    assert!(
        error.contains("damaged") || error == "model-ply-count",
        "{error}"
    );
}

#[test]
fn a_ply_list_count_larger_than_the_rest_of_the_file_is_refused() {
    let mut body = Vec::new();
    for value in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        body.extend_from_slice(&value.to_le_bytes());
    }
    body.push(255);
    body.extend_from_slice(&[0; 12]);
    assert_eq!(
        try_read(Ply, &ply_binary(3, 1, &body), &ModelLimits::default()).unwrap_err(),
        "model-ply-count"
    );
}
