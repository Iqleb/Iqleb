use super::support::*;
use crate::common::options::options_for;
use std::path::{Path, PathBuf};

fn parquet_fixture(dir: &Path) -> PathBuf {
    let csv = dir.join("fixture.csv");
    std::fs::write(&csv, CSV).unwrap();
    let parquet = dir.join("fixture.parquet");
    iqleb_core::convert(
        &csv,
        &parquet,
        &iqleb_core::ConvertOptions::default(),
        |_| {},
    )
    .expect("seed a valid Parquet fixture");
    parquet
}

#[test]
fn a_compressed_binary_input_is_refused_before_the_reader_runs() {
    let dir = tempfile::tempdir().unwrap();
    let parquet = parquet_fixture(dir.path());
    let wrapped = gzip(
        dir.path(),
        "source.parquet.gz",
        &std::fs::read(&parquet).unwrap(),
    );
    let output = dir.path().join("output.csv");
    let sentinel = b"keep this existing output";
    std::fs::write(&output, sentinel).unwrap();

    let error = iqleb_core::convert(
        &wrapped,
        &output,
        &options_for(iqleb_core::OutputFormat::Csv),
        |_| {},
    )
    .expect_err("a gzipped Parquet path must be refused");
    assert_eq!(error.kind(), "unsupported-compressed-input");
    assert!(
        error.to_string().contains("compression suffix"),
        "the refusal must name the compression suffix: {error}"
    );
    assert_eq!(std::fs::read(&output).unwrap(), sentinel);
    assert!(
        holds_no_temporary(dir.path()),
        "a refusal before reading leaves no temporary output"
    );
}

#[test]
fn a_compression_wrapper_is_refused_for_every_non_text_family_without_reading_bytes() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "source.parquet.gz",
        "source.arrow.zst",
        "source.feather.zstd",
        "source.avro.bz2",
        "source.orc.xz",
        "source.sqlite.lzma",
        "source.db.gz",
        "source.xlsx.gz",
        "source.xls.gz",
        "source.xlsb.gz",
        "source.ods.gz",
        "source.png.gz",
        "source.jpg.gz",
        "source.gif.zst",
        "source.tiff.gz",
        "source.webp.gz",
        "source.bmp.gz",
        "source.pdf.gz",
        "source.docx.gz",
        "source.md.gz",
        "source.markdown.gz",
    ] {
        let wrapped = dir.path().join(name);
        std::fs::write(&wrapped, CSV).unwrap();
        let error = iqleb_core::inspect(&wrapped, None).expect_err(name);
        assert_eq!(error.kind(), "unsupported-compressed-input", "{name}");
    }
}
