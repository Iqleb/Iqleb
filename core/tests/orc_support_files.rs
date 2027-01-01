use crate::common::options::options_for;
use arrow::array::RecordBatch;
use iqleb_core::{convert, OutputFormat};
use orc_rust::proto::{CompressionKind, Footer, PostScript};
use orc_rust::ArrowWriterBuilder;
use prost::Message;
use std::path::{Path, PathBuf};

pub(crate) fn fixture_path(folder: &str, name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(folder)
        .join(name)
}

pub(crate) fn orc_to_csv(input: &Path) -> String {
    let scratch = tempfile::tempdir().expect("create scratch directory");
    let output = scratch.path().join("converted.csv");
    let options = options_for(OutputFormat::Csv);
    convert(input, &output, &options, |_| {}).expect("ORC conversion should succeed");
    std::fs::read_to_string(output).expect("read converted CSV")
}

pub(crate) fn copy_to(dir: &Path, source: &Path) -> PathBuf {
    let target = dir.join(source.file_name().expect("fixture file name"));
    std::fs::copy(source, &target).expect("copy ORC fixture");
    target
}

pub(crate) fn orc_of(batch: &RecordBatch) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut writer = ArrowWriterBuilder::new(&mut bytes, batch.schema())
        .try_build()
        .expect("create ORC writer");
    writer.write(batch).expect("write ORC batch");
    writer.close().expect("close ORC fixture");
    bytes
}

pub(crate) fn split_tail(bytes: &[u8]) -> (usize, PostScript, Footer) {
    let postscript_start = bytes.len() - 1 - *bytes.last().unwrap() as usize;
    let postscript = PostScript::decode(&bytes[postscript_start..bytes.len() - 1])
        .expect("decode ORC postscript");
    let footer_start = postscript_start - postscript.footer_length() as usize;
    let footer = Footer::decode(&bytes[footer_start..postscript_start]).expect("decode ORC footer");
    (footer_start, postscript, footer)
}

pub(crate) fn with_tail(
    mut file: Vec<u8>,
    metadata: &[u8],
    footer: &[u8],
    postscript: PostScript,
) -> Vec<u8> {
    let postscript = PostScript {
        metadata_length: Some(metadata.len() as u64),
        footer_length: Some(footer.len() as u64),
        ..postscript
    }
    .encode_to_vec();
    file.extend_from_slice(metadata);
    file.extend_from_slice(footer);
    file.extend_from_slice(&postscript);
    file.push(postscript.len() as u8);
    file
}

pub(crate) fn rewrite_footer(bytes: &[u8], edit: impl FnOnce(&mut Footer)) -> Vec<u8> {
    let (footer_start, postscript, mut footer) = split_tail(bytes);
    edit(&mut footer);
    let metadata_start = footer_start - postscript.metadata_length() as usize;
    with_tail(
        bytes[..metadata_start].to_vec(),
        &bytes[metadata_start..footer_start],
        &footer.encode_to_vec(),
        postscript,
    )
}

pub(crate) fn uncompressed_orc(
    file: Vec<u8>,
    footer: &Footer,
    writer_version: Option<u32>,
) -> Vec<u8> {
    let postscript = PostScript {
        compression: Some(CompressionKind::None as i32),
        version: vec![0, 12],
        writer_version,
        magic: Some("ORC".to_string()),
        ..Default::default()
    };
    with_tail(file, &[], &footer.encode_to_vec(), postscript)
}

pub(crate) fn disagreements(dir: &Path, prefix: &str) -> (usize, Vec<String>) {
    let mut checked = 0;
    let mut wrong = Vec::new();
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .expect("list ORC directory")
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| {
            path.extension().is_some_and(|ext| ext == "orc")
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with(prefix))
        })
        .collect();
    names.sort();
    for orc in names {
        let expected = std::fs::read_to_string(orc.with_extension("csv")).expect("expected CSV");
        checked += 1;
        if orc_to_csv(&orc) != expected {
            wrong.push(orc.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    (checked, wrong)
}
