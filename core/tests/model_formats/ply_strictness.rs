use iqleb_core::model::ModelFormat::Ply;
use iqleb_core::model::{read_model, write_model, Cancel, Model, ModelFormat, ModelLimits};

use super::support::{read, try_read};

fn ascii_vertices(colour: &str) -> Vec<u8> {
    format!("ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0 {colour} 0 0\n1 0 0 0 0 0\n0 1 0 0 0 0\n3 0 1 2\n").into_bytes()
}

#[test]
fn an_indented_comment_keeps_its_text() {
    let bytes = b"ply\nformat ascii 1.0\n  comment hello there\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";
    assert_eq!(read(Ply, bytes).header, ["hello there"]);
}

#[test]
fn ascii_line_numbers_continue_from_the_header() {
    let mut bytes = ascii_vertices("0");
    let header_lines = bytes.iter().filter(|&&b| b == b'\n').count() - 4;
    let at = bytes.windows(8).position(|w| w == b"0 0 0 0 ").unwrap();
    bytes.splice(at..at, std::iter::repeat_n(b' ', 40));
    let limits = ModelLimits {
        line_bytes: 45,
        ..ModelLimits::default()
    };
    let error = read_model(Ply, &bytes, &limits, &Cancel::never())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(&format!("Line {} ", header_lines + 1)),
        "{error}"
    );
}

#[test]
fn a_binary_body_one_byte_short_is_refused_by_count() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n".to_vec();
    bytes.extend_from_slice(&[0; 11]);
    assert_eq!(
        try_read(Ply, &bytes, &ModelLimits::default()).unwrap_err(),
        "model-ply-count"
    );
}

#[test]
fn a_face_element_before_the_vertex_element_is_read() {
    let bytes = b"ply\nformat ascii 1.0\nelement face 1\nproperty list uchar int vertex_indices\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nend_header\n3 0 1 2\n0 0 0\n1 0 0\n0 1 0\n";
    assert_eq!(read(Ply, bytes).triangles, [[0, 1, 2]]);
}

#[test]
fn ascii_colours_outside_whole_bytes_are_damage() {
    assert!(try_read(Ply, &ascii_vertices("255"), &ModelLimits::default()).is_ok());
    for colour in ["-1", "1.5", "256", "nan", "inf"] {
        assert!(
            try_read(Ply, &ascii_vertices(colour), &ModelLimits::default()).is_err(),
            "{colour}"
        );
    }
}

#[test]
fn a_vertex_index_beyond_i32_is_not_written() {
    let model = Model {
        positions: vec![[0.0; 3]; 3],
        triangles: vec![[0, 1, u32::MAX]],
        ..Model::default()
    };
    assert!(write_model(&model, ModelFormat::Ply, "x.mtl", &Cancel::never()).is_err());
}

#[test]
fn a_face_list_longer_than_the_face_limit_is_refused_before_it_is_read() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n".to_vec();
    bytes.extend_from_slice(&[0; 36]);
    bytes.push(255);
    bytes.extend_from_slice(&[0; 1020]);
    let limits = ModelLimits {
        faces: 4,
        ..ModelLimits::default()
    };
    assert_eq!(
        try_read(Ply, &bytes, &limits).unwrap_err(),
        "model-face-count"
    );
}

#[test]
fn a_one_byte_row_element_may_fill_the_rest_of_a_binary_file() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nelement tag 4\nproperty uchar a\nend_header\n".to_vec();
    for value in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[3, 0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]);
    bytes.extend_from_slice(&[1, 2, 3, 4]);
    let model = read(Ply, &bytes);
    assert!(model.dropped.contains(&("element 'tag'".to_owned(), 4)));
}

#[test]
fn an_unknown_element_before_the_faces_is_skipped_row_by_row() {
    let bytes = b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement tag 2\nproperty uchar a\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n7\n8\n3 0 1 2\n";
    let model = read(Ply, bytes);
    assert_eq!(model.triangles, [[0, 1, 2]]);
    assert!(model.dropped.contains(&("element 'tag'".to_owned(), 2)));
}

#[test]
fn any_list_longer_than_the_face_limit_is_refused() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement extra 1\nproperty list uchar uchar items\nend_header\n".to_vec();
    bytes.extend_from_slice(&[0; 36]);
    bytes.push(200);
    bytes.extend_from_slice(&[0; 200]);
    let limits = ModelLimits {
        faces: 4,
        ..ModelLimits::default()
    };
    assert_eq!(
        try_read(Ply, &bytes, &limits).unwrap_err(),
        "model-face-count"
    );
}

#[test]
fn an_empty_list_is_a_short_face_not_a_limit_refusal() {
    let bytes = b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n0\n";
    let limits = ModelLimits {
        faces: 4,
        ..ModelLimits::default()
    };
    let error = try_read(Ply, bytes, &limits).unwrap_err();
    assert!(error.contains("has 0 corners"), "{error}");
}

#[test]
fn a_repeated_vertex_property_is_refused_by_name() {
    for name in ["x", "ny", "red", "alpha"] {
        let bytes = format!(
            "ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nproperty float nx\nproperty float ny\nproperty float nz\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nproperty uchar alpha\nproperty uchar {name}\nend_header\n1 2 3 0 0 1 4 5 6 255 7\n"
        );
        let error = try_read(Ply, bytes.as_bytes(), &ModelLimits::default()).unwrap_err();
        assert!(
            error.contains(&format!("repeated vertex property '{name}'")),
            "{error}"
        );
    }
}
