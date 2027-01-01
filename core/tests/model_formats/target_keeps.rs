use iqleb_core::model::ModelFormat;
use iqleb_core::{NoteKind, OutputFormat};
use iqleb_formats::{model_target_keeps, ModelKeeps};

use super::support::{convert_file, read};

const OBJ: &str = "mtllib scene.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nvn 0 0 1\nvn 0 0 1\nvn 0 0 1\no body\ng lid\nusemtl red\nf 1/1/1 2/2/2 3/3/3\n";
const PLY: &str = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nproperty float nx\nproperty float ny\nproperty float nz\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0 0 0 1 255 0 0\n1 0 0 0 0 1 0 255 0\n0 1 0 0 0 1 0 0 255\n3 0 1 2\n";

const SOURCES: [(&str, &str); 2] = [("obj", OBJ), ("ply", PLY)];

fn features(keeps: ModelKeeps) -> [(&'static str, bool, &'static [&'static str]); 5] {
    [
        ("vertex normals", keeps.normals, &["obj", "ply"]),
        ("texture coordinates", keeps.texture_coordinates, &["obj"]),
        ("vertex colours", keeps.vertex_colours, &["ply"]),
        ("groups and objects", keeps.groups, &["obj"]),
        ("materials", keeps.materials, &["obj"]),
    ]
}

fn dropped(source: &str, text: &str, target: OutputFormat) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("in.{source}"));
    std::fs::write(&input, text).unwrap();
    let (_, report) = convert_file(&input, dir.path(), target).unwrap();
    report
        .note_details
        .iter()
        .filter(|detail| detail.kind == NoteKind::ModelFeaturesDropped)
        .flat_map(|detail| detail.columns.clone())
        .collect()
}

#[test]
fn the_sources_carry_the_features_the_table_speaks_of() {
    let obj = iqleb_core::ModelInspection::from_model(&read(ModelFormat::Obj, OBJ.as_bytes()));
    assert!(obj.has_normals && obj.has_texture_coordinates && !obj.has_vertex_colours);
    assert_eq!((obj.objects, obj.groups, obj.materials), (1, 1, 1));
    let ply = iqleb_core::ModelInspection::from_model(&read(ModelFormat::Ply, PLY.as_bytes()));
    assert!(ply.has_normals && ply.has_vertex_colours && !ply.has_texture_coordinates);
}

#[test]
fn a_feature_the_table_marks_as_not_kept_is_named_by_the_conversion_and_a_kept_one_is_not() {
    let mut targets = 0;
    let mut decided = 0;
    for target in OutputFormat::ALL {
        let Some(keeps) = model_target_keeps(target) else {
            continue;
        };
        targets += 1;
        for (source, text) in SOURCES {
            if source == target.token() {
                continue;
            }
            let named = dropped(source, text, target);
            for (feature, kept, carried_by) in features(keeps) {
                if !carried_by.contains(&source) {
                    continue;
                }
                decided += 1;
                assert_eq!(
                    named.iter().any(|name| name == feature),
                    !kept,
                    "{source} to {target:?}: {feature} in {named:?}"
                );
            }
        }
    }
    assert_eq!(targets, 3);
    assert_eq!(decided, 6 + 2 + 4);
}

#[test]
fn a_target_keeps_what_its_own_format_carries() {
    for (source, text, format) in [
        ("obj", OBJ, ModelFormat::Obj),
        ("ply", PLY, ModelFormat::Ply),
    ] {
        let target = OutputFormat::ALL
            .into_iter()
            .find(|target| target.token() == source)
            .unwrap();
        let keeps = model_target_keeps(target).unwrap();
        let named: Vec<String> =
            iqleb_core::model::model_notes(&read(format, text.as_bytes()), format)
                .into_iter()
                .filter(|note| note.class == iqleb_core::model::NoteClass::Dropped)
                .map(|note| note.feature)
                .collect();
        for (feature, kept, carried_by) in features(keeps) {
            if carried_by.contains(&source) {
                assert!(kept, "{source}: {feature}");
                assert!(
                    !named.iter().any(|name| name == feature),
                    "{source}: {feature}"
                );
            }
        }
    }
}
