use std::io::Write;
use std::path::{Path, PathBuf};

use iqleb_core::{ConvertOptions, OutputFormat};

pub(super) fn write_input(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

pub(super) fn options(to: OutputFormat) -> ConvertOptions {
    ConvertOptions {
        to,
        ..Default::default()
    }
}

pub(super) fn zip_of(members: &[(&str, &str)]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in members {
        writer
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(text.as_bytes()).unwrap();
    }
    writer.finish().unwrap().into_inner()
}
