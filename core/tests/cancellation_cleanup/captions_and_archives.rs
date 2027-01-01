use std::io::Write;
use std::path::Path;

use iqleb_core::{ConvertOptions, OutputFormat};
use tempfile::TempDir;

use super::{converted, fixture_copy, sweep_offered, Refusals};

const CUES: usize = 3000;
const ENTRIES: usize = 200;

fn check(input: &Path) {
    let repack = input
        .extension()
        .is_some_and(|extension| !["srt", "vtt", "ass", "lrc"].iter().any(|c| *c == extension));
    let options = ConvertOptions {
        archive_level: repack.then_some(1),
        frame_rate: (!repack).then_some(25.0),
        ..ConvertOptions::default()
    };
    let sweep = sweep_offered(input, &options, Refusals::Allowed);
    println!("{}: {sweep:?}", input.display());
    if repack {
        let sweep = sweep_offered(input, &ConvertOptions::default(), Refusals::Allowed);
        println!("{} without a level: {sweep:?}", input.display());
    }
}

fn srt() -> String {
    (0..CUES)
        .map(|i| {
            let (minute, second) = (i / 60, i % 60);
            format!(
                "{}\n00:{minute:02}:{second:02},000 --> 00:{minute:02}:{second:02},500\nLine {i}\n\n",
                i + 1
            )
        })
        .collect()
}

fn check_captions(to: OutputFormat) {
    let dir = TempDir::new().unwrap();
    check(&converted(dir.path(), "in.srt", srt().as_bytes(), to));
}

fn zip_bytes(extension: &str, body: &[u8]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for index in 0..ENTRIES {
        writer
            .start_file(
                format!("{index:04}.{extension}"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
        writer.write_all(body).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn check_archive(to: OutputFormat) {
    let dir = TempDir::new().unwrap();
    check(&converted(
        dir.path(),
        "in.zip",
        &zip_bytes("txt", b"entry body"),
        to,
    ));
}

#[test]
fn srt_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("in.srt");
    std::fs::write(&path, srt()).unwrap();
    check(&path);
}

#[test]
fn vtt_routes_clean_up() {
    check_captions(OutputFormat::Vtt);
}

#[test]
fn ass_routes_clean_up() {
    check_captions(OutputFormat::Ass);
}

#[test]
fn lrc_routes_clean_up() {
    check_captions(OutputFormat::Lrc);
}

#[test]
fn zip_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("in.zip");
    std::fs::write(&path, zip_bytes("txt", b"entry body")).unwrap();
    check(&path);
}

#[test]
fn tar_routes_clean_up() {
    check_archive(OutputFormat::Tar);
}

#[test]
fn tar_gz_routes_clean_up() {
    check_archive(OutputFormat::TarGz);
}

#[test]
fn tar_zst_routes_clean_up() {
    check_archive(OutputFormat::TarZst);
}

#[test]
fn seven_z_routes_clean_up() {
    check_archive(OutputFormat::SevenZ);
}

#[test]
fn cbz_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    let source = dir.path().join("page.png");
    let image = iqleb_image::DecodedImage::from_rgba8(8, 8, vec![128; 256]).unwrap();
    iqleb_image::encode_to_path(&source, &image, iqleb_image::ImageOptions::default()).unwrap();
    let inputs = TempDir::new().unwrap();
    let path = inputs.path().join("in.cbz");
    std::fs::write(&path, zip_bytes("png", &std::fs::read(source).unwrap())).unwrap();
    check(&path);
}

#[test]
fn gzip_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("in.bin.gz");
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&vec![7u8; 4 << 20]).unwrap();
    std::fs::write(&path, encoder.finish().unwrap()).unwrap();
    check(&path);
}

#[test]
fn cab_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    check(&fixture_copy(dir.path(), "cab/mszip.cab"));
}

#[test]
fn iso_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    check(&fixture_copy(dir.path(), "iso/plain.iso"));
}

#[test]
fn single_entry_archive_routes_clean_up() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("in.zip");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    writer
        .start_file("only.bin", zip::write::SimpleFileOptions::default())
        .unwrap();
    writer.write_all(&vec![7u8; 4 << 20]).unwrap();
    writer.finish().unwrap();
    check(&path);
}
