// Shared by several test binaries; not every binary uses every helper.
#![allow(dead_code)]

#[cfg(target_os = "linux")]
pub mod address_space;
pub mod arrow_fixtures;
#[cfg(target_os = "linux")]
pub mod capped_child;
pub mod csv_text;
pub mod cut_file;
pub mod damage_sweep;
pub mod dirs;
pub mod document_damage_sweep;
pub mod edge_cases;
pub mod error_fields;
pub mod ipc_file;
pub mod markdown_lists;
pub mod nested_floats;
pub mod ods_book;
pub mod options;
pub mod packages;
pub mod parallel;
pub mod parquet_footer;
pub mod parquet_pages;
pub mod photo_docx;
pub mod reason_locales;
pub mod rich;
pub mod sqlite;
pub mod unqueued;
pub mod utf16;
pub mod video;
pub mod xls_book;
pub mod xls_grid;
pub mod xlsb_book;
pub mod xlsx_book;
pub mod xz_fixture;
pub mod zip_hosts;

use iqleb_core::{convert, ConvertOptions, ConvertReport, Inspection, IqlebError, OutputFormat};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Output;
#[cfg(windows)]
use std::process::{Command, Stdio};

#[cfg(windows)]
pub fn make_junction(link: &Path, target: &Path) {
    let status = Command::new("cmd")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .stdout(Stdio::null())
        .status()
        .expect("run mklink");
    assert!(status.success(), "mklink /J failed");
}

pub fn passed_one_test(child: &Output) -> bool {
    child.status.success()
        && String::from_utf8_lossy(&child.stdout).contains("test result: ok. 1 passed;")
}

/// Writes `content` to `name` inside `dir` and returns the path.
pub fn write_file(dir: &Path, name: &str, content: impl AsRef<[u8]>) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, content).expect("write test input");
    path
}

/// Converts `input` to `to` in the same directory and returns the output path.
pub fn convert_to(input: &Path, to: OutputFormat) -> PathBuf {
    let output = input.with_extension(to.extension());
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).expect("conversion should succeed");
    output
}

fn convert_into(
    input: &Path,
    output: &Path,
    to: OutputFormat,
) -> Result<ConvertReport, IqlebError> {
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    convert(input, output, &options, |_| {})
}

pub fn to_markdown(input: &Path, output: &Path) -> Result<ConvertReport, IqlebError> {
    convert_into(input, output, OutputFormat::Markdown)
}

pub fn to_plain_text(input: &Path, output: &Path) -> Result<ConvertReport, IqlebError> {
    convert_into(input, output, OutputFormat::PlainText)
}

/// Shorthand: inspect a file and panic on error.
pub fn inspect(path: &Path) -> Inspection {
    iqleb_core::inspect(path, None).expect("inspect should succeed")
}

/// (name, type-label) pairs from an inspection, for compact assertions.
pub fn schema_of(info: &Inspection) -> Vec<(String, String)> {
    info.columns
        .iter()
        .map(|c| (c.name.clone(), c.ui_type.to_string()))
        .collect()
}

pub fn assert_picture_properties_match_drawings(docx: &Path, pictures: usize) {
    let mut xml = String::new();
    zip::ZipArchive::new(std::fs::File::open(docx).expect("open DOCX"))
        .expect("DOCX is a ZIP package")
        .by_name("word/document.xml")
        .expect("DOCX main document part")
        .read_to_string(&mut xml)
        .expect("UTF-8 main document part");
    let drawings = xml.split("<wp:docPr ").skip(1).collect::<Vec<_>>();
    assert_eq!(drawings.len(), pictures, "{}", docx.display());
    for (index, drawing) in drawings.iter().enumerate() {
        let identity = format!("id=\"{0}\" name=\"Image {0}\"", index + 1);
        assert!(drawing.starts_with(&identity), "{drawing}");
        assert!(
            drawing.contains(&format!(
                "<pic:nvPicPr><pic:cNvPr {identity}/><pic:cNvPicPr/></pic:nvPicPr>"
            )),
            "{drawing}"
        );
    }
}
