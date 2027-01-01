use iqleb_core::model::ModelFormat;
use iqleb_core::OutputFormat;

use super::support::{convert_file, fixture_path, read};

const SCENE: &str = "mtllib scene.mtl\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0 0 1\nvn 0 0 1\ng base\nusemtl red\nf 1//1 2//1 3//1 4//1\ng wall\nusemtl blue\nf 1//1 2//1 5//1\ng roof\nusemtl red\nf 2//1 3//1 5//1\nf 3//1 4//1 5//1\n";

fn scene(dir: &std::path::Path) -> std::path::PathBuf {
    let input = dir.join("scene.obj");
    std::fs::write(&input, SCENE).unwrap();
    input
}

#[test]
fn an_obj_reports_its_groups_materials_and_library() {
    let dir = tempfile::tempdir().unwrap();
    let info = iqleb_core::inspect(&scene(dir.path()), None).unwrap();
    let model = info.model.unwrap();
    assert_eq!(model.groups, 3);
    assert_eq!(model.materials, 2);
    assert_eq!(model.objects, 0);
    assert_eq!(model.material_library.as_deref(), Some("scene.mtl"));
    assert_eq!(model.vertices, 5);
    assert_eq!(model.triangles, 5);
    assert_eq!(model.polygons_triangulated, 1);
    assert!(model.has_normals);
    assert!(!model.has_texture_coordinates && !model.has_vertex_colours);
}

#[test]
fn the_triangle_count_is_the_one_the_written_stl_declares() {
    let dir = tempfile::tempdir().unwrap();
    let input = scene(dir.path());
    let triangles = iqleb_core::inspect(&input, None)
        .unwrap()
        .model
        .unwrap()
        .triangles;
    let (output, _) = convert_file(&input, dir.path(), OutputFormat::Stl).unwrap();
    let stl = std::fs::read(&output).unwrap();
    let declared = u32::from_le_bytes(stl[80..84].try_into().unwrap());
    assert_eq!(u64::from(declared), triangles);
    assert_eq!(stl.len() as u64, 84 + 50 * triangles);
    assert_eq!(
        read(ModelFormat::Stl, &stl).triangles.len() as u64,
        triangles
    );
}

#[test]
fn the_facts_are_written_in_camel_case_and_the_library_only_when_there_is_one() {
    let dir = tempfile::tempdir().unwrap();
    let json =
        serde_json::to_value(iqleb_core::inspect(&scene(dir.path()), None).unwrap()).unwrap();
    assert_eq!(
        json["model"],
        serde_json::json!({
            "triangles": 5,
            "vertices": 5,
            "objects": 0,
            "groups": 3,
            "materials": 2,
            "hasNormals": true,
            "hasTextureCoordinates": false,
            "hasVertexColours": false,
            "materialLibrary": "scene.mtl",
            "polygonsTriangulated": 1,
        })
    );
    let cube =
        serde_json::to_value(iqleb_core::inspect(&fixture_path("cube.binary.stl"), None).unwrap())
            .unwrap();
    assert_eq!(cube["model"]["triangles"], 12);
    assert!(cube["model"].get("materialLibrary").is_none());
}

#[test]
fn a_file_that_is_no_model_has_no_model_facts() {
    let dir = tempfile::tempdir().unwrap();
    let table = dir.path().join("table.csv");
    std::fs::write(&table, "a,b\n1,2\n").unwrap();
    let json = serde_json::to_value(iqleb_core::inspect(&table, None).unwrap()).unwrap();
    assert!(json.get("model").is_none());
}
