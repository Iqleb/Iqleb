#![cfg(unix)]

use crate::common;
use crate::common::options::options_for as options;

use common::write_file;
use iqleb_core::teardown::TempOutput;
use iqleb_core::{
    convert, convert_on_existing, ClaimedFile, ConversionCancellation, OnExisting, OutputFormat,
};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const TABULAR: [OutputFormat; 8] = [
    OutputFormat::Csv,
    OutputFormat::Tsv,
    OutputFormat::Jsonl,
    OutputFormat::Json,
    OutputFormat::Parquet,
    OutputFormat::Arrow,
    OutputFormat::Xlsx,
    OutputFormat::Psv,
];

const IMAGES: [OutputFormat; 7] = [
    OutputFormat::Png,
    OutputFormat::Jpeg,
    OutputFormat::Tiff,
    OutputFormat::Bmp,
    OutputFormat::Webp,
    OutputFormat::Gif,
    OutputFormat::Pdf,
];

fn mode_of(path: &Path) -> u32 {
    std::fs::symlink_metadata(path)
        .unwrap()
        .permissions()
        .mode()
        & 0o777
}

fn default_mode_in(dir: &Path) -> u32 {
    let probe = dir.join("mode-probe");
    std::fs::File::create(&probe).unwrap();
    let mode = mode_of(&probe);
    std::fs::remove_file(&probe).unwrap();
    mode
}

fn staging_files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.to_string_lossy().ends_with(".iqleb-tmp"))
        .collect()
}

fn table(dir: &Path, to: OutputFormat) -> PathBuf {
    let (name, separator) = match to {
        OutputFormat::Csv => ("data.tsv", '\t'),
        _ => ("data.csv", ','),
    };
    let mut text = format!("id{separator}name\n");
    for row in 0..2000 {
        text.push_str(&format!("{row}{separator}name{row}\n"));
    }
    write_file(dir, name, text)
}

fn input_for(dir: &Path, to: OutputFormat) -> PathBuf {
    if IMAGES.contains(&to) {
        picture(dir)
    } else {
        table(dir, to)
    }
}

fn picture(dir: &Path) -> PathBuf {
    let image = iqleb_image::DecodedImage::from_rgba8(4, 4, vec![255; 64]).unwrap();
    let path = dir.join("photo.png");
    iqleb_image::encode_to_path(&path, &image, iqleb_image::ImageOptions::default()).unwrap();
    path
}

fn staging_modes_seen_during(
    input: &Path,
    output: &Path,
    to: OutputFormat,
    on_existing: OnExisting,
) -> Vec<u32> {
    let dir = output.parent().unwrap().to_path_buf();
    let mut seen = Vec::new();
    convert_on_existing(
        input,
        output,
        &options(to),
        on_existing,
        &ConversionCancellation::new(),
        |_| seen.extend(staging_files(&dir).iter().map(|path| mode_of(path))),
    )
    .unwrap();
    seen
}

#[test]
fn a_tabular_staging_file_is_owner_only_while_the_conversion_runs() {
    for to in TABULAR {
        let dir = tempfile::tempdir().unwrap();
        let input = input_for(dir.path(), to);
        let output = dir.path().join(format!("out.{}", to.extension()));
        let seen = staging_modes_seen_during(&input, &output, to, OnExisting::Replace);
        assert!(
            !seen.is_empty(),
            "{to}: the staging file was never observed"
        );
        assert!(seen.iter().all(|mode| *mode == 0o600), "{to}: {seen:?}");
    }
}

#[test]
fn a_pdf_staging_file_is_owner_only_while_the_conversion_runs() {
    let dir = tempfile::tempdir().unwrap();
    let input = picture(dir.path());
    let output = dir.path().join("out.pdf");
    let seen = staging_modes_seen_during(&input, &output, OutputFormat::Pdf, OnExisting::Replace);
    assert!(!seen.is_empty(), "the staging file was never observed");
    assert!(seen.iter().all(|mode| *mode == 0o600), "{seen:?}");
}

#[test]
fn a_staging_file_stays_owner_only_after_data_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.bin");
    let temp = TempOutput::reserve(&output).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(temp.path())
        .unwrap()
        .write_all(b"data")
        .unwrap();
    assert_eq!(mode_of(temp.path()), 0o600);
}

#[test]
fn a_claimed_file_and_a_reservation_marker_are_created_owner_only() {
    let dir = tempfile::tempdir().unwrap();
    let claimed = ClaimedFile::create(&dir.path().join(".claimed")).unwrap();
    let reserved = ClaimedFile::reserve(&dir.path().join(".reserved")).unwrap();
    assert_eq!(mode_of(claimed.path()), 0o600);
    assert_eq!(mode_of(reserved.path()), 0o600);
}

#[test]
fn a_new_output_gets_the_default_mode_when_published() {
    for to in TABULAR.into_iter().chain(IMAGES) {
        let dir = tempfile::tempdir().unwrap();
        let input = input_for(dir.path(), to);
        let output = dir.path().join(format!("out.{}", to.extension()));
        convert(&input, &output, &options(to), |_| {}).unwrap();
        assert_eq!(mode_of(&output), default_mode_in(dir.path()), "{to}");
        assert_eq!(staging_files(dir.path()), Vec::<PathBuf>::new(), "{to}");
    }
}

#[test]
fn an_overwrite_keeps_the_existing_permission_bits() {
    for mode in [0o600, 0o644, 0o664, 0o444, 0o755, 0o000] {
        for to in TABULAR.into_iter().chain(IMAGES) {
            let dir = tempfile::tempdir().unwrap();
            let input = input_for(dir.path(), to);
            let output = dir.path().join(format!("out.{}", to.extension()));
            std::fs::write(&output, b"old").unwrap();
            std::fs::set_permissions(&output, std::fs::Permissions::from_mode(mode)).unwrap();
            convert(&input, &output, &options(to), |_| {}).unwrap();
            assert_eq!(mode_of(&output), mode, "{to} over {mode:o}");
        }
    }
}

#[test]
fn a_skipped_overwrite_publishes_a_new_output_with_the_default_mode() {
    let dir = tempfile::tempdir().unwrap();
    let input = table(dir.path(), OutputFormat::Jsonl);
    let output = dir.path().join("out.jsonl");
    let seen =
        staging_modes_seen_during(&input, &output, OutputFormat::Jsonl, OnExisting::Preserve);
    assert!(seen.iter().all(|mode| *mode == 0o600), "{seen:?}");
    assert_eq!(mode_of(&output), default_mode_in(dir.path()));
}
