use std::path::PathBuf;

use iqleb_cli::OutputCompression;
use iqleb_core::{Compression, OutputFormat};

pub(crate) fn apply_output_compression(
    path: PathBuf,
    to: OutputFormat,
    compression: Option<OutputCompression>,
) -> Result<PathBuf, String> {
    let Some(compression) = compression else {
        return Ok(path);
    };
    if !matches!(
        to,
        OutputFormat::Csv
            | OutputFormat::Tsv
            | OutputFormat::Psv
            | OutputFormat::DelimitedText
            | OutputFormat::Json
            | OutputFormat::Jsonl
    ) {
        if compression == OutputCompression::None {
            return Ok(path);
        }
        return Err(format!(
            "--output-compression {compression} only applies to tabular text outputs (CSV, TSV, PSV, delimited text, JSON, JSONL), not {to}."
        ));
    }
    let existing = Compression::from_path(&path);
    if existing.is_compressed() {
        if existing == compression.into() {
            return Ok(path);
        }
        return Err(format!(
            "--output-compression {compression} conflicts with compressed destination '{}'.",
            path.display()
        ));
    }
    if compression == OutputCompression::None {
        return Ok(path);
    }
    let suffix = compression
        .suffix()
        .expect("compressed output has a suffix");
    let mut file_name = path
        .file_name()
        .ok_or_else(|| format!("output path '{}' has no file name", path.display()))?
        .to_os_string();
    file_name.push(".");
    file_name.push(suffix);
    Ok(path.with_file_name(file_name))
}

pub(super) fn compressed_example(
    file_name: &str,
    compression: Option<OutputCompression>,
) -> String {
    match compression.filter(|compression| compression.is_compressed()) {
        Some(compression) => format!("{file_name}.{}", compression.suffix().unwrap()),
        None => file_name.to_string(),
    }
}
