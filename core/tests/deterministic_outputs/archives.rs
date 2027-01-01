use crate::support::{assert_all_deterministic, assert_deterministic};
use iqleb_core::OutputFormat;
use std::io::Write;
use std::path::{Path, PathBuf};

fn zip_of(dir: &Path, name: &str, entries: usize) -> PathBuf {
    let path = dir.join(name);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for entry in 0..entries {
        zip.start_file(format!("folder_{}/file_{entry}.txt", entry % 5), options)
            .unwrap();
        zip.write_all(format!("line {entry}\n").repeat(200).as_bytes())
            .unwrap();
    }
    zip.finish().unwrap();
    path
}

fn container_is_deterministic(to: OutputFormat) {
    let dir = tempfile::tempdir().unwrap();
    let zip = zip_of(dir.path(), "many.zip", 40);
    let tar = crate::common::convert_to(&zip, OutputFormat::Tar);
    let mut inputs = Vec::new();
    if to != OutputFormat::Zip {
        inputs.push(zip);
    }
    if to != OutputFormat::Tar {
        inputs.push(tar);
    }
    assert_all_deterministic(&inputs, to);
}

fn single_file_is_deterministic(to: OutputFormat) {
    let dir = tempfile::tempdir().unwrap();
    assert_deterministic(&zip_of(dir.path(), "one.zip", 1), to);
}

#[test]
fn zip_writer_is_deterministic() {
    container_is_deterministic(OutputFormat::Zip);
}

#[test]
fn tar_writer_is_deterministic() {
    container_is_deterministic(OutputFormat::Tar);
}

#[test]
fn tar_gz_writer_is_deterministic() {
    container_is_deterministic(OutputFormat::TarGz);
}

#[test]
fn tar_zst_writer_is_deterministic() {
    container_is_deterministic(OutputFormat::TarZst);
}

#[test]
fn tar_xz_writer_is_deterministic() {
    container_is_deterministic(OutputFormat::TarXz);
}

#[test]
fn tar_bz2_writer_is_deterministic() {
    container_is_deterministic(OutputFormat::TarBz2);
}

#[test]
fn seven_z_writer_is_deterministic() {
    container_is_deterministic(OutputFormat::SevenZ);
}

#[test]
fn gzip_writer_is_deterministic() {
    single_file_is_deterministic(OutputFormat::Gz);
}

#[test]
fn zstandard_writer_is_deterministic() {
    single_file_is_deterministic(OutputFormat::Zst);
}

#[test]
fn xz_writer_is_deterministic() {
    single_file_is_deterministic(OutputFormat::Xz);
}

#[test]
fn bzip2_writer_is_deterministic() {
    single_file_is_deterministic(OutputFormat::Bz2);
}

#[test]
fn lz4_writer_is_deterministic() {
    single_file_is_deterministic(OutputFormat::Lz4);
}
