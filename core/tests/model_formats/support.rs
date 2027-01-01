use crate::common::options::options_for;
use std::path::{Path, PathBuf};

use iqleb_core::model::{read_model, write_model, Cancel, Model, ModelFormat, ModelLimits};
use iqleb_core::{convert, ConvertReport, IqlebError, OutputFormat};

pub fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/models")
        .join(name)
}

pub fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixture_path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

pub fn read(format: ModelFormat, bytes: &[u8]) -> Model {
    read_model(format, bytes, &ModelLimits::default(), &Cancel::never()).unwrap()
}

pub fn triangle() -> Model {
    Model {
        positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        triangles: vec![[0, 1, 2]],
        ..Model::default()
    }
}

pub fn corners(model: &Model) -> Vec<[f32; 3]> {
    model
        .triangles
        .iter()
        .flatten()
        .map(|&index| model.positions[index as usize])
        .collect()
}

pub fn try_read(format: ModelFormat, bytes: &[u8], limits: &ModelLimits) -> Result<Model, String> {
    read_model(format, bytes, limits, &Cancel::never()).map_err(|error| {
        error
            .refusal_code()
            .map_or_else(|| error.to_string(), str::to_owned)
    })
}

pub fn write(model: &Model, format: ModelFormat) -> Vec<u8> {
    write_model(model, format, "out.mtl", &Cancel::never())
        .unwrap()
        .bytes
}

pub fn convert_file(
    input: &Path,
    dir: &Path,
    to: OutputFormat,
) -> Result<(PathBuf, ConvertReport), IqlebError> {
    let output = dir.join(format!("out.{}", to.extension()));
    let options = options_for(to);
    let report = convert(input, &output, &options, |_| {})?;
    Ok((output, report))
}

pub fn note_columns(report: &ConvertReport) -> Vec<(String, u64)> {
    report
        .note_details
        .iter()
        .map(|detail| (detail.columns.join(","), detail.count.unwrap_or(0)))
        .collect()
}

pub fn ply_binary(vertices: u32, faces: u32, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "ply\nformat binary_little_endian 1.0\nelement vertex {vertices}\nproperty float x\nproperty float y\nproperty float z\nelement face {faces}\nproperty list uchar int vertex_indices\nend_header\n"
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

pub fn stl_binary(declared: u32, triangles: usize) -> Vec<u8> {
    let mut out = vec![0u8; 80];
    out.extend_from_slice(&declared.to_le_bytes());
    for _ in 0..triangles {
        for value in [
            0.0f32, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0,
        ] {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&[0, 0]);
    }
    out
}
