use iqleb_core::model::ModelFormat::{self, Obj, Ply, Stl};
use iqleb_core::model::{model_notes, Model};

use super::support::{corners, read};

const INEXACT: &str = "concave polygons triangulated inexactly";
const DART: [[f32; 3]; 4] = [
    [1.0, 0.0, 0.0],
    [4.0, 4.0, 0.0],
    [1.0, 1.0, 0.0],
    [-2.0, 4.0, 0.0],
];
const NOTCHED: [[f32; 3]; 5] = [
    [0.0, 0.0, 0.0],
    [4.0, 0.0, 0.0],
    [4.0, 4.0, 0.0],
    [2.0, 1.0, 0.0],
    [0.0, 4.0, 0.0],
];
const U_SHAPE: [[f32; 3]; 8] = [
    [0.0, 0.0, 0.0],
    [6.0, 0.0, 0.0],
    [6.0, 6.0, 0.0],
    [4.0, 6.0, 0.0],
    [4.0, 2.0, 0.0],
    [2.0, 2.0, 0.0],
    [2.0, 6.0, 0.0],
    [0.0, 6.0, 0.0],
];

fn turned(points: &[[f32; 3]], by: usize) -> Vec<[f32; 3]> {
    let mut points = points.to_vec();
    points.rotate_left(by);
    points
}

fn vertex_lines(points: &[[f32; 3]], prefix: &str) -> String {
    points
        .iter()
        .map(|[x, y, z]| format!("{prefix}{x} {y} {z}\n"))
        .collect()
}

fn model(format: ModelFormat, points: &[[f32; 3]], faces: usize) -> Model {
    let count = points.len();
    let text = if format == Obj {
        let face: String = (1..=count).map(|at| format!(" {at}")).collect();
        vertex_lines(points, "v ") + &format!("f{face}\n").repeat(faces)
    } else {
        ply(points, faces, false)
    };
    read(format, text.as_bytes())
}

fn ply(points: &[[f32; 3]], faces: usize, faces_first: bool) -> String {
    let count = points.len();
    let face: String = (0..count).map(|at| format!(" {at}")).collect();
    let vertex_head =
        format!("element vertex {count}\nproperty float x\nproperty float y\nproperty float z\n");
    let face_head = format!("element face {faces}\nproperty list int int vertex_indices\n");
    let vertex_body = vertex_lines(points, "");
    let face_body = format!("{count}{face}\n").repeat(faces);
    let (head, body) = if faces_first {
        (face_head + &vertex_head, face_body + &vertex_body)
    } else {
        (vertex_head + &face_head, vertex_body + &face_body)
    };
    format!("ply\nformat ascii 1.0\n{head}end_header\n{body}")
}

fn doubled_areas(model: &Model) -> Vec<f32> {
    corners(model)
        .chunks(3)
        .map(|t| {
            (t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[1][1] - t[0][1]) * (t[2][0] - t[0][0])
        })
        .collect()
}

fn inexact(model: &Model) -> Vec<u64> {
    model_notes(model, Stl)
        .iter()
        .filter(|note| note.feature == INEXACT)
        .map(|note| {
            assert_eq!(note.code(), "modelRepresentationChanged");
            note.count
        })
        .collect()
}

#[test]
fn a_concave_face_is_covered_exactly_from_every_first_corner() {
    for format in [Obj, Ply] {
        for (points, doubled) in [(&DART[..], 6.0), (&NOTCHED[..], 20.0)] {
            for by in 0..points.len() {
                let model = model(format, &turned(points, by), 1);
                let areas = doubled_areas(&model);
                assert_eq!(areas.len(), points.len() - 2);
                assert!(
                    areas.iter().all(|&area| area >= 0.0),
                    "{format:?} {by}: {areas:?}"
                );
                assert_eq!(areas.iter().sum::<f32>(), doubled, "{format:?} {by}");
                assert_eq!(inexact(&model), [0u64; 0], "{format:?} {by}");
            }
        }
    }
}

#[test]
fn faces_that_no_fan_covers_are_counted_in_one_note() {
    for format in [Obj, Ply] {
        let model = model(format, &U_SHAPE, 2);
        assert_eq!(inexact(&model), [2], "{format:?}");
        assert_eq!(model.triangles[0], [0, 1, 2], "{format:?}");
        assert_eq!(model.polygons_triangulated, 2, "{format:?}");
    }
}

#[test]
fn a_ply_face_element_before_the_vertices_is_judged_like_one_after_them() {
    for points in [
        &DART[..],
        &NOTCHED[..],
        &U_SHAPE[..],
        &turned(&NOTCHED, 1)[..],
    ] {
        let first = read(Ply, ply(points, 2, true).as_bytes());
        let last = read(Ply, ply(points, 2, false).as_bytes());
        assert_eq!(first.triangles, last.triangles);
        assert_eq!(inexact(&first), inexact(&last));
    }
    let concave = read(Ply, ply(&turned(&NOTCHED, 1), 1, true).as_bytes());
    assert!(doubled_areas(&concave).iter().all(|&area| area >= 0.0));
}

#[test]
fn convex_collinear_and_zero_area_faces_keep_their_first_corner() {
    let hexagon = [
        [2.0, 0.0, 1.0],
        [1.0, 1.7, 1.0],
        [-1.0, 1.7, 1.0],
        [-2.0, 0.0, 1.0],
        [-1.0, -1.7, 1.0],
        [1.0, -1.7, 1.0],
    ];
    let collinear = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 2.0, 0.0],
        [0.0, 2.0, 0.0],
    ];
    let line = [
        [0.0, 0.0, 0.0],
        [3.0, 3.0, 3.0],
        [1.0, 1.0, 1.0],
        [2.0, 2.0, 2.0],
    ];
    for format in [Obj, Ply] {
        for points in [&hexagon[..], &collinear[..], &line[..], &[[1.0; 3]; 5][..]] {
            let model = model(format, points, 1);
            let fan: Vec<[u32; 3]> = (1..points.len() as u32 - 1)
                .map(|at| [0, at, at + 1])
                .collect();
            assert_eq!(model.triangles, fan, "{format:?}");
            assert_eq!(inexact(&model), [0u64; 0], "{format:?}");
        }
    }
}

#[test]
fn a_large_face_is_tried_from_its_first_corner_only() {
    let count = 9_000;
    let mut points: Vec<[f32; 3]> = (0..count)
        .map(|at| {
            let angle = at as f32 / count as f32 * std::f32::consts::TAU;
            [angle.cos() * 1_000.0, angle.sin() * 1_000.0, 0.0]
        })
        .collect();
    for format in [Obj, Ply] {
        assert_eq!(inexact(&model(format, &points, 1)), [0u64; 0], "{format:?}");
    }
    points[count / 2] = [900.0, 0.5, 0.0];
    for format in [Obj, Ply] {
        let model = model(format, &points, 1);
        assert_eq!(inexact(&model), [1], "{format:?}");
        assert_eq!(model.triangles[0], [0, 1, 2], "{format:?}");
    }
}

#[test]
fn texture_and_normal_indices_stay_with_their_corner() {
    let points = turned(&NOTCHED, 1);
    let uvs: String = points
        .iter()
        .map(|[x, y, _]| format!("vt {x} {y}\n"))
        .collect();
    let normals: String = points
        .iter()
        .map(|[x, y, _]| format!("vn {x} {y} 1\n"))
        .collect();
    let text = vertex_lines(&points, "v ") + &uvs + &normals + "f 1/1/1 2/2/2 3/3/3 4/4/4 5/5/5\n";
    let model = read(Obj, text.as_bytes());
    assert_ne!(model.triangles[0], [0, 1, 2]);
    for (at, [x, y, _]) in model.positions.iter().enumerate() {
        assert_eq!(model.uvs.as_ref().unwrap()[at], [*x, *y]);
        assert_eq!(model.normals.as_ref().unwrap()[at], [*x, *y, 1.0]);
    }
}

#[test]
fn rounded_points_on_the_edges_of_a_convex_face_do_not_move_its_fan() {
    let rectangle = [
        [0.0, 0.0],
        [0.3, 0.0],
        [0.7, 0.0],
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
    ];
    let sides = [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]];
    let mut square = Vec::new();
    let mut at = [0.0f64; 2];
    for [x, y] in sides {
        for _ in 0..8 {
            square.push(at);
            at = [at[0] + x * 1.25, at[1] + y * 1.25];
        }
    }
    for (outline, offset) in [(&rectangle[..], 100.0), (&square[..], 10_000.0)] {
        for step in 0..60 {
            let (sin, cos) = (f64::from(step) * 0.1).sin_cos();
            let points: Vec<[f32; 3]> = outline
                .iter()
                .map(|[x, y]| [x * cos - y * sin + offset, x * sin + y * cos + offset, 0.0])
                .map(|point| point.map(|value| value as f32))
                .collect();
            for format in [Obj, Ply] {
                let model = model(format, &points, 1);
                assert_eq!(model.triangles[0], [0, 1, 2], "{format:?} {offset} {step}");
                assert_eq!(inexact(&model), [0u64; 0], "{format:?} {offset} {step}");
            }
        }
    }
}
