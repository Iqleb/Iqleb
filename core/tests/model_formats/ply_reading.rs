use iqleb_core::model::ModelFormat::Ply;
use iqleb_core::model::ModelLimits;

use super::support::{fixture, read, try_read, write};

fn dropped(model: &iqleb_core::model::Model) -> Vec<(&str, u64)> {
    model
        .dropped
        .iter()
        .map(|(n, c)| (n.as_str(), *c))
        .collect()
}

#[test]
fn ascii_little_and_big_endian_cubes_agree() {
    let le = read(Ply, &fixture("cube.le.ply"));
    let be = read(Ply, &fixture("cube.be.ply"));
    assert_eq!(le.positions, be.positions);
    assert_eq!(le.triangles, be.triangles);
    assert_eq!(le.colors, be.colors);
    assert_eq!(le.triangles.len(), 12);
    assert_eq!(le.colors.as_ref().unwrap()[0], [255, 0, 0, 255]);
    let ascii = read(Ply, &fixture("cube.ascii.ply"));
    assert_eq!(ascii.positions, le.positions);
    assert_eq!(ascii.triangles.len(), 12);
    assert_eq!(ascii.polygons_triangulated, 6);
}

#[test]
fn colours_normals_comments_and_other_properties_are_handled() {
    let model = read(Ply, &fixture("cube.ascii.ply"));
    assert_eq!(model.normals.as_ref().unwrap()[3], [0.0, 0.0, 1.0]);
    assert_eq!(model.colors.as_ref().unwrap()[7], [10, 20, 30, 255]);
    assert_eq!(model.header, ["cube from the Iqleb fixture generator"]);
    assert_eq!(
        dropped(&model),
        [
            ("obj_info lines", 1),
            ("vertex property 'quality'", 8),
            ("face property 'flags'", 6),
            ("element 'edge'", 2)
        ]
    );
}

#[test]
fn written_ply_is_binary_little_endian_and_reads_back_exactly() {
    let model = read(Ply, &fixture("cube.ascii.ply"));
    let bytes = write(&model, Ply);
    assert!(bytes.starts_with(b"ply\nformat binary_little_endian 1.0\n"));
    assert_eq!(bytes, write(&model, Ply));
    let again = read(Ply, &bytes);
    assert_eq!(again.positions, model.positions);
    assert_eq!(again.triangles, model.triangles);
    assert_eq!(again.normals, model.normals);
    assert_eq!(again.colors, model.colors);
    assert_eq!(again.header, model.header);
}

#[test]
fn double_coordinates_are_narrowed_and_counted() {
    let mut bytes = b"ply\nformat binary_little_endian 1.0\nelement vertex 3\nproperty double x\nproperty double y\nproperty double z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n".to_vec();
    for value in [0.1f64, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[3, 0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]);
    let model = read(Ply, &bytes);
    assert_eq!(model.positions[0][0], 0.1f32);
    assert_eq!(
        dropped(&model),
        [("coordinates narrowed to single precision", 1)]
    );
}

#[test]
fn a_face_naming_a_missing_vertex_is_damage() {
    let mut bytes = b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 9\n".to_vec();
    let error = try_read(Ply, &bytes, &ModelLimits::default()).unwrap_err();
    assert!(error.contains("damaged"), "{error}");
    bytes.truncate(bytes.len() - 8);
    assert!(try_read(Ply, &bytes, &ModelLimits::default()).is_err());
}

#[test]
fn a_ply_without_faces_is_refused_as_no_surface() {
    let bytes = b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n0 0 0\n";
    assert_eq!(
        try_read(Ply, bytes, &ModelLimits::default()).unwrap_err(),
        "model-no-faces"
    );
}

#[test]
fn a_vertex_list_property_with_an_empty_list_is_skipped_not_indexed() {
    let text = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nproperty list uchar int extra\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0 0\n1 0 0 0\n0 1 0 2 5 6\n3 0 1 2\n";
    let model = read(Ply, text.as_bytes());
    assert_eq!(model.positions.len(), 3);
    assert_eq!(model.triangles, [[0, 1, 2]]);
    assert!(dropped(&model).contains(&("vertex property 'extra'", 3)));
}

#[test]
fn bytes_after_the_last_element_are_counted_not_ignored() {
    let mut body = Vec::new();
    for value in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        body.extend_from_slice(&value.to_le_bytes());
    }
    body.push(3);
    for index in [0i32, 1, 2] {
        body.extend_from_slice(&index.to_le_bytes());
    }
    body.extend_from_slice(b"WXYZ");
    let model = read(Ply, &super::support::ply_binary(3, 1, &body));
    assert_eq!(model.triangles.len(), 1);
    assert_eq!(dropped(&model), [("data after the last element", 4)]);
}

#[test]
fn a_face_list_of_faces_plus_two_corners_fits_and_one_more_is_refused() {
    let polygon = |corners: usize| {
        let mut text = String::from("ply\nformat ascii 1.0\nelement vertex 8\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n");
        for at in 0..8 {
            text += &format!("{at} 0 0\n");
        }
        text += &format!("{corners}");
        for at in 0..corners {
            text += &format!(" {}", at % 8);
        }
        text + "\n"
    };
    let limits = ModelLimits {
        faces: 5,
        ..ModelLimits::default()
    };
    assert_eq!(
        try_read(Ply, polygon(7).as_bytes(), &limits)
            .unwrap()
            .triangles
            .len(),
        5
    );
    assert_eq!(
        try_read(Ply, polygon(8).as_bytes(), &limits).unwrap_err(),
        "model-face-count"
    );
}

#[test]
fn ascii_values_after_the_last_element_are_counted_by_their_length() {
    let text = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n7 88\n";
    let model = read(Ply, text.as_bytes());
    assert_eq!(dropped(&model), [("data after the last element", 5)]);
}

#[test]
fn white_space_after_the_last_element_is_not_data() {
    let mut body = Vec::new();
    for value in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        body.extend_from_slice(&value.to_le_bytes());
    }
    body.push(3);
    for index in [0i32, 1, 2] {
        body.extend_from_slice(&index.to_le_bytes());
    }
    body.extend_from_slice(b"\r\n");
    let model = read(Ply, &super::support::ply_binary(3, 1, &body));
    assert!(dropped(&model).is_empty());
}
