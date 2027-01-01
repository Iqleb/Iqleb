use crate::common::options::options_for;
use iqleb_core::model::ModelFormat::{Obj, Ply, Stl};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};

use super::support::{convert_file, fixture, fixture_path, note_columns, read};

#[test]
fn every_route_converts_a_fixture_and_the_output_reads_back() {
    let routes = [
        ("cube.binary.stl", OutputFormat::Obj, Obj),
        ("cube.binary.stl", OutputFormat::Ply, Ply),
        ("cube.ascii.stl", OutputFormat::Obj, Obj),
        ("cube.obj", OutputFormat::Stl, Stl),
        ("cube.obj", OutputFormat::Ply, Ply),
        ("cube.ascii.ply", OutputFormat::Stl, Stl),
        ("cube.le.ply", OutputFormat::Obj, Obj),
        ("cube.be.ply", OutputFormat::Stl, Stl),
    ];
    for (name, to, format) in routes {
        let dir = tempfile::tempdir().unwrap();
        let (output, report) = convert_file(&fixture_path(name), dir.path(), to).unwrap();
        let model = read(format, &std::fs::read(&output).unwrap());
        assert_eq!(model.triangles.len(), 12, "{name} to {to:?}");
        assert_eq!(report.input_bytes, fixture(name).len() as u64);
        assert_eq!(
            report.output_bytes,
            std::fs::metadata(&output).unwrap().len()
        );
    }
}

#[test]
fn conversion_is_deterministic() {
    for (name, to) in [
        ("cube.obj", OutputFormat::Ply),
        ("cube.le.ply", OutputFormat::Stl),
        ("cube.binary.stl", OutputFormat::Obj),
    ] {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let (a, _) = convert_file(&fixture_path(name), first.path(), to).unwrap();
        let (b, _) = convert_file(&fixture_path(name), second.path(), to).unwrap();
        assert_eq!(std::fs::read(a).unwrap(), std::fs::read(b).unwrap());
    }
}

fn sorted(report: &iqleb_core::ConvertReport) -> Vec<(String, u64)> {
    let mut notes = note_columns(report);
    notes.sort();
    notes
}

fn expect(mut pairs: Vec<(&str, u64)>) -> Vec<(String, u64)> {
    pairs.sort();
    pairs
        .into_iter()
        .map(|(name, count)| (name.to_owned(), count))
        .collect()
}

fn with_library(dir: &std::path::Path) -> std::path::PathBuf {
    for name in ["cube.obj", "cube.mtl"] {
        std::fs::copy(fixture_path(name), dir.join(name)).unwrap();
    }
    dir.join("cube.obj")
}

#[test]
fn obj_to_stl_reports_everything_the_target_cannot_hold() {
    let dir = tempfile::tempdir().unwrap();
    let input = with_library(dir.path());
    let vertices = read(Obj, &fixture("cube.obj")).positions.len() as u64;
    let (_, report) = convert_file(&input, dir.path(), OutputFormat::Stl).unwrap();
    assert_eq!(
        sorted(&report),
        expect(vec![
            ("smoothing groups", 6),
            ("material properties", 4),
            ("polygons triangulated", 6),
            ("texture coordinates", vertices),
            ("vertex normals", vertices),
            ("groups and objects", 3),
            ("materials", 2),
            ("texture references", 1),
            ("shared vertices written once per triangle", 36 - vertices),
            ("facet normals computed from vertex winding", 12),
        ])
    );
}

#[test]
fn obj_to_ply_keeps_normals_and_drops_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let input = with_library(dir.path());
    let vertices = read(Obj, &fixture("cube.obj")).positions.len() as u64;
    let (_, report) = convert_file(&input, dir.path(), OutputFormat::Ply).unwrap();
    assert_eq!(
        sorted(&report),
        expect(vec![
            ("smoothing groups", 6),
            ("material properties", 4),
            ("polygons triangulated", 6),
            ("texture coordinates", vertices),
            ("groups and objects", 3),
            ("materials", 2),
            ("texture references", 1),
        ])
    );
}

#[test]
fn a_missing_material_library_is_reported_and_the_conversion_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(fixture_path("no-library.obj"), dir.path().join("in.obj")).unwrap();
    let (output, report) =
        convert_file(&dir.path().join("in.obj"), dir.path(), OutputFormat::Stl).unwrap();
    assert!(output.exists());
    assert_eq!(
        sorted(&report),
        expect(vec![
            ("material library that was not found", 1),
            ("materials", 1),
            ("facet normals computed from vertex winding", 1),
        ])
    );
}

#[test]
fn stl_to_obj_and_ply_report_facet_normals_and_ply_to_stl_reports_colours_and_normals() {
    let dir = tempfile::tempdir().unwrap();
    let (_, report) = convert_file(
        &fixture_path("cube.binary.stl"),
        dir.path(),
        OutputFormat::Obj,
    )
    .unwrap();
    assert_eq!(
        sorted(&report),
        expect(vec![("facet normals", 12), ("header text lines", 1)])
    );
    let (_, report) = convert_file(
        &fixture_path("cube.binary.stl"),
        dir.path(),
        OutputFormat::Ply,
    )
    .unwrap();
    assert_eq!(sorted(&report), expect(vec![("facet normals", 12)]));
    let (_, report) = convert_file(
        &fixture_path("cube.ascii.ply"),
        dir.path(),
        OutputFormat::Stl,
    )
    .unwrap();
    assert_eq!(
        sorted(&report),
        expect(vec![
            ("obj_info lines", 1),
            ("vertex property 'quality'", 8),
            ("face property 'flags'", 6),
            ("element 'edge'", 2),
            ("polygons triangulated", 6),
            ("vertex normals", 8),
            ("vertex colours", 8),
            ("shared vertices written once per triangle", 36 - 8),
            ("facet normals computed from vertex winding", 12),
        ])
    );
}

#[test]
fn a_conversion_that_loses_and_changes_nothing_reports_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (output, report) =
        convert_file(&fixture_path("plain.obj"), dir.path(), OutputFormat::Ply).unwrap();
    assert!(report.notes.is_empty() && report.note_details.is_empty());
    let (_, report) = convert_file(&output, dir.path(), OutputFormat::Obj).unwrap();
    assert!(report.notes.is_empty());
}

#[test]
fn fail_on_loss_refuses_a_lossy_route_and_accepts_one_that_only_converts() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.stl");
    let options = ConvertOptions {
        to: OutputFormat::Stl,
        fail_on_loss: true,
        ..ConvertOptions::default()
    };
    let error = convert(&fixture_path("cube.ascii.ply"), &output, &options, |_| {}).unwrap_err();
    assert!(matches!(error, IqlebError::FidelityLoss { .. }), "{error}");
    assert!(!output.exists());
    std::fs::copy(fixture_path("plain.obj"), dir.path().join("plain.obj")).unwrap();
    convert(&dir.path().join("plain.obj"), &output, &options, |_| {}).unwrap();
    assert!(output.exists());
}

#[test]
fn a_model_converted_over_itself_or_to_its_own_format_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.stl");
    std::fs::copy(fixture_path("cube.binary.stl"), &input).unwrap();
    let options = options_for(OutputFormat::Obj);
    let error = convert(&input, &input, &options, |_| {}).unwrap_err();
    assert!(matches!(error, IqlebError::OutputIsInput { .. }), "{error}");
    let same = options_for(OutputFormat::Stl);
    let error = convert(&input, &dir.path().join("out.stl"), &same, |_| {}).unwrap_err();
    assert!(
        matches!(error, IqlebError::UnsupportedConversion { .. }),
        "{error}"
    );
}

#[test]
fn a_refusal_surfaces_as_model_refused_with_its_code() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("empty.obj");
    std::fs::write(&input, "v 0 0 0\n").unwrap();
    let error = convert_file(&input, dir.path(), OutputFormat::Stl).unwrap_err();
    assert_eq!(error.kind(), "model-refused");
    assert!(error
        .fields()
        .contains(&("refusal", "model-no-faces".to_owned())));
}

#[test]
fn a_library_with_a_space_in_its_name_is_found_beside_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let text = std::fs::read_to_string(fixture_path("cube.obj"))
        .unwrap()
        .replace("mtllib cube.mtl", "mtllib my cube.mtl");
    std::fs::write(dir.path().join("my cube.obj"), text).unwrap();
    std::fs::copy(fixture_path("cube.mtl"), dir.path().join("my cube.mtl")).unwrap();
    let (_, report) = convert_file(
        &dir.path().join("my cube.obj"),
        dir.path(),
        OutputFormat::Ply,
    )
    .unwrap();
    let notes = note_columns(&report);
    assert!(!notes.iter().any(|(feature, _)| feature.contains("library")));
    assert!(notes.contains(&("texture references".to_owned(), 1)));
}
