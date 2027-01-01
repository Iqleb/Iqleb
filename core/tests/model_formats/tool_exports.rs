use iqleb_core::model::ModelFormat::{self, Obj, Ply, Stl};
use iqleb_core::OutputFormat;

use super::support::{convert_file, corners, fixture, fixture_path, note_columns, read};

const EXPORTS: [(ModelFormat, &str); 6] = [
    (Obj, "tools/blender-cube.obj"),
    (Ply, "tools/blender-cube.ply"),
    (Stl, "tools/blender-cube.stl"),
    (Obj, "tools/prusaslicer-cube.obj"),
    (Stl, "tools/prusaslicer-cube.stl"),
    (Ply, "tools/meshlab-cube.ply"),
];

type Notes = &'static [(&'static str, u64)];

fn output_format(format: ModelFormat) -> OutputFormat {
    match format {
        Stl => OutputFormat::Stl,
        Obj => OutputFormat::Obj,
        Ply => OutputFormat::Ply,
    }
}

#[test]
fn every_tool_export_reads_as_the_twelve_triangles_of_a_cube() {
    for (format, name) in EXPORTS {
        let model = read(format, &fixture(name));
        assert_eq!(model.triangles.len(), 12, "{name}");
        let corners = corners(&model);
        for axis in 0..3 {
            let low = corners.iter().map(|c| c[axis]).fold(f32::MAX, f32::min);
            let high = corners.iter().map(|c| c[axis]).fold(f32::MIN, f32::max);
            assert_eq!(high - low, 2.0, "{name} axis {axis}");
        }
    }
}

#[test]
fn the_blender_obj_keeps_its_quads_normals_coordinates_and_materials() {
    let model = read(Obj, &fixture("tools/blender-cube.obj"));
    assert_eq!(model.polygons_triangulated, 6);
    assert!(model.normals.is_some());
    assert!(model.uvs.is_some());
    assert_eq!(model.material_library.as_deref(), Some("blender-cube.mtl"));
    let names: Vec<&str> = model.materials.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Red", "Blue"]);
    assert!(!model.ranges.is_empty());
    assert!(model
        .ranges
        .iter()
        .all(|range| range.object.as_deref() == Some("Cube")));
}

#[test]
fn the_ply_exports_carry_vertex_colours_and_normals() {
    for name in ["tools/blender-cube.ply", "tools/meshlab-cube.ply"] {
        let model = read(Ply, &fixture(name));
        assert_eq!(model.positions.len(), 8, "{name}");
        assert_eq!(model.normals.as_ref().map(Vec::len), Some(8), "{name}");
        let expected: Vec<[u8; 4]> = (0..8u8)
            .map(|v| [(v & 1) * 254, (v >> 1 & 1) * 254, (v >> 2 & 1) * 254, 255])
            .collect();
        assert_eq!(model.colors.unwrap(), expected, "{name}");
    }
    let blender = read(Ply, &fixture("tools/blender-cube.ply"));
    assert_eq!(blender.polygons_triangulated, 6);
}

#[test]
fn every_tool_export_converts_to_both_other_formats_with_the_same_geometry() {
    let dir = tempfile::tempdir().unwrap();
    for (format, name) in EXPORTS {
        let expected = corners(&read(format, &fixture(name)));
        for target in [Stl, Obj, Ply].into_iter().filter(|&t| t != format) {
            let (output, report) =
                convert_file(&fixture_path(name), dir.path(), output_format(target)).unwrap();
            let written = read(target, &std::fs::read(&output).unwrap());
            assert_eq!(corners(&written), expected, "{name} to {target:?}");
            assert!(report.output_bytes > 0, "{name} to {target:?}");
        }
    }
}

#[test]
fn converting_the_tool_exports_reports_what_each_target_drops() {
    let dir = tempfile::tempdir().unwrap();
    let cases: [(&str, OutputFormat, Notes); 4] = [
        (
            "tools/blender-cube.obj",
            OutputFormat::Ply,
            &[
                ("texture coordinates", 24),
                ("groups and objects", 1),
                ("materials", 2),
            ],
        ),
        (
            "tools/blender-cube.ply",
            OutputFormat::Obj,
            &[("vertex colours", 8)],
        ),
        (
            "tools/meshlab-cube.ply",
            OutputFormat::Stl,
            &[("vertex colours", 8), ("vertex normals", 8)],
        ),
        (
            "tools/prusaslicer-cube.obj",
            OutputFormat::Stl,
            &[("facet normals computed from vertex winding", 12)],
        ),
    ];
    for (name, to, expected) in cases {
        let (_, report) = convert_file(&fixture_path(name), dir.path(), to).unwrap();
        let found = note_columns(&report);
        for (feature, count) in expected {
            assert!(
                found.contains(&((*feature).to_owned(), *count)),
                "{name} to {to:?}: {found:?}"
            );
        }
    }
}

#[test]
fn the_normals_of_the_blender_exports_survive_obj_and_ply() {
    let dir = tempfile::tempdir().unwrap();
    for (name, from, to) in [
        ("tools/blender-cube.obj", Obj, Ply),
        ("tools/blender-cube.ply", Ply, Obj),
    ] {
        let (output, _) = convert_file(&fixture_path(name), dir.path(), output_format(to)).unwrap();
        let written = read(to, &std::fs::read(&output).unwrap());
        assert_eq!(
            written.normals,
            read(from, &fixture(name)).normals,
            "{name}"
        );
    }
}
