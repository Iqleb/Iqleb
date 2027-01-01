use iqleb_core::model::ModelFormat::{Obj, Ply, Stl};
use iqleb_core::OutputFormat;

use super::support::{convert_file, corners, fixture, fixture_path, read};

const BINARY: &str = "tools/openscad-bracket-binary.stl";
const ASCII: &str = "tools/openscad-bracket-ascii.stl";
const FACETS: usize = 124;

fn bounds(corners: &[[f32; 3]]) -> [[f32; 3]; 2] {
    let along = |pick: fn(f32, f32) -> f32, start: f32| {
        [0, 1, 2].map(|axis| corners.iter().map(|c| c[axis]).fold(start, pick))
    };
    [along(f32::min, f32::MAX), along(f32::max, f32::MIN)]
}

fn volume(corners: &[[f32; 3]]) -> f64 {
    corners
        .as_chunks::<3>()
        .0
        .iter()
        .map(|facet| {
            let [a, b, c] = [facet[0], facet[1], facet[2]].map(|p| p.map(f64::from));
            (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0
        })
        .sum()
}

#[test]
fn both_openscad_encodings_read_as_the_drilled_bracket() {
    for name in [BINARY, ASCII] {
        let model = read(Stl, &fixture(name));
        assert_eq!(model.triangles.len(), FACETS, "{name}");
        let corners = corners(&model);
        assert_eq!(bounds(&corners), [[0.0; 3], [40.0, 20.0, 30.0]], "{name}");
        assert_eq!(
            corners[..3],
            [[40.0, 0.0, 5.0], [40.0, 20.0, 0.0], [40.0, 20.0, 5.0]],
            "{name}"
        );
        assert!(
            (volume(&corners) - 6125.0).abs() < 0.01,
            "{name}: {}",
            volume(&corners)
        );
    }
}

#[test]
fn the_openscad_bracket_converts_to_obj_and_ply_with_the_same_facets() {
    let dir = tempfile::tempdir().unwrap();
    for name in [BINARY, ASCII] {
        let expected = corners(&read(Stl, &fixture(name)));
        for (format, target) in [(Obj, OutputFormat::Obj), (Ply, OutputFormat::Ply)] {
            let (output, _) = convert_file(&fixture_path(name), dir.path(), target).unwrap();
            let written = read(format, &std::fs::read(&output).unwrap());
            assert_eq!(corners(&written), expected, "{name} to {format:?}");
        }
    }
}
