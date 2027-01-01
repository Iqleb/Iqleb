use super::support::{converted_file, file};
use std::io::{Cursor, Read, Write};
use std::path::Path;

use iqleb_core::archive::ArchiveInspection;
use iqleb_core::{convert, inspect, ConvertOptions, InputFormat, OutputFormat};
use zip::write::SimpleFileOptions;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Entry {
    name: String,
    directory: bool,
    bytes: u64,
}

fn entry(name: &str, directory: bool, bytes: u64) -> Entry {
    Entry {
        name: name.to_owned(),
        directory,
        bytes,
    }
}

const MEMBERS: [(&str, &[u8]); 7] = [
    ("docs/", b""),
    ("docs/a.txt", b"alpha"),
    ("docs/deep/er/b.bin", b"\x00\x01\x02"),
    ("empty.txt", b""),
    ("caf\u{e9}.txt", b"accent"),
    ("hollow/", b""),
    ("top.csv", b"a,b\n1,2\n"),
];

fn expected() -> Vec<Entry> {
    let mut entries: Vec<Entry> = MEMBERS
        .iter()
        .map(|(name, body)| {
            entry(
                name.trim_end_matches('/'),
                name.ends_with('/'),
                body.len() as u64,
            )
        })
        .collect();
    entries.sort();
    entries
}

fn zip_of(members: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in members {
        if name.ends_with('/') {
            zip.add_directory(*name, SimpleFileOptions::default())
                .expect("directory");
        } else {
            zip.start_file(*name, SimpleFileOptions::default())
                .expect("entry");
            zip.write_all(body).expect("body");
        }
    }
    zip.finish().expect("finish").into_inner()
}

fn tar_of(members: &[(&str, &[u8])]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (name, body) in members {
        let mut header = [0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[100..108].copy_from_slice(b"0000644\0");
        header[108..116].copy_from_slice(b"0000000\0");
        header[116..124].copy_from_slice(b"0000000\0");
        header[124..136].copy_from_slice(format!("{:011o}\0", body.len()).as_bytes());
        header[136..148].copy_from_slice(b"00000000000\0");
        header[148..156].copy_from_slice(b"        ");
        header[156] = if name.ends_with('/') { b'5' } else { b'0' };
        header[257..265].copy_from_slice(b"ustar\x0000");
        let sum: u32 = header.iter().map(|&byte| u32::from(byte)).sum();
        header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        bytes.extend(header);
        bytes.extend_from_slice(body);
        bytes.resize(bytes.len().next_multiple_of(512), 0);
    }
    bytes.resize(bytes.len() + 1024, 0);
    bytes
}

fn gzipped(body: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(body).expect("compress");
    encoder.finish().expect("finish")
}

fn text(field: &[u8]) -> String {
    let end = field.iter().position(|&byte| byte == 0);
    String::from_utf8(field[..end.unwrap_or(field.len())].to_vec()).expect("UTF-8")
}

fn tar_entries(bytes: &[u8]) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut long = None;
    let mut at = 0;
    while at + 512 <= bytes.len() && bytes[at] != 0 {
        let header = &bytes[at..at + 512];
        let size = u64::from_str_radix(text(&header[124..136]).trim(), 8).expect("size");
        let body = &bytes[at + 512..at + 512 + size as usize];
        match header[156] {
            b'x' => {
                long = String::from_utf8_lossy(body)
                    .lines()
                    .find_map(|line| line.split_once(" path=").map(|(_, path)| path.to_owned()));
            }
            b'L' => long = Some(text(body)),
            kind => {
                let prefix = text(&header[345..500]);
                let name = long.take().unwrap_or_else(|| {
                    let name = text(&header[..100]);
                    if prefix.is_empty() {
                        name
                    } else {
                        format!("{prefix}/{name}")
                    }
                });
                entries.push(entry(name.trim_end_matches('/'), kind == b'5', size));
            }
        }
        at += 512 + (size as usize).next_multiple_of(512);
    }
    entries
}

fn listed(path: &Path, to: OutputFormat) -> Vec<Entry> {
    let bytes = std::fs::read(path).expect("read archive");
    let mut entries = match to {
        OutputFormat::Zip => {
            let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).expect("ZIP");
            (0..zip.len())
                .map(|index| {
                    let member = zip.by_index(index).expect("member");
                    entry(
                        member.name().expect("name").trim_end_matches('/'),
                        member.is_dir(),
                        member.size(),
                    )
                })
                .collect()
        }
        OutputFormat::TarGz => {
            let mut plain = Vec::new();
            flate2::read::GzDecoder::new(bytes.as_slice())
                .read_to_end(&mut plain)
                .expect("gzip");
            tar_entries(&plain)
        }
        _ => tar_entries(&bytes),
    };
    entries.sort();
    entries
}

fn described(input: &Path) -> (InputFormat, ArchiveInspection) {
    let info = inspect(input, None).expect("inspect");
    (info.format, info.archive.expect("archive"))
}

fn assert_reports(reported: &ArchiveInspection, written: &[Entry]) {
    let directories = written.iter().filter(|entry| entry.directory).count() as u64;
    assert_eq!(reported.entries, written.len() as u64, "entries");
    assert_eq!(reported.directories, directories, "directories");
    assert_eq!(reported.files, written.len() as u64 - directories, "files");
    assert_eq!(
        reported.declared_bytes,
        written.iter().map(|entry| entry.bytes).sum::<u64>()
    );
    let mut roots: Vec<&str> = written
        .iter()
        .map(|entry| entry.name.split('/').next().expect("root"))
        .collect();
    roots.sort_unstable();
    roots.dedup();
    let mut top: Vec<&str> = reported.top_level.iter().map(String::as_str).collect();
    top.sort_unstable();
    assert_eq!(top, roots, "top-level names");
    for row in &reported.top_level_entries {
        let under: Vec<&Entry> = written
            .iter()
            .filter(|entry| entry.name.split('/').next() == Some(row.name.as_str()))
            .collect();
        let files = under.iter().filter(|entry| !entry.directory).count();
        assert_eq!(row.files, files as u64, "{}", row.name);
        assert_eq!(
            row.bytes,
            under.iter().map(|entry| entry.bytes).sum::<u64>()
        );
    }
}

fn check(name: &str, bytes: &[u8], format: InputFormat, targets: [OutputFormat; 2]) {
    let (_source, input) = file(name, bytes);
    let (detected, reported) = described(&input);
    assert_eq!(detected, format);
    for to in targets {
        let (_dir, output) = converted_file(&input, to);
        let written = listed(&output, to);
        assert_eq!(written, expected(), "{to:?}");
        assert_reports(&reported, &written);
        assert_reports(&described(&output).1, &written);
    }
}

#[test]
fn zip_entries_survive_repacking() {
    check(
        "a.zip",
        &zip_of(&MEMBERS),
        InputFormat::Zip,
        [OutputFormat::Tar, OutputFormat::TarGz],
    );
}

#[test]
fn tar_entries_survive_repacking() {
    check(
        "a.tar",
        &tar_of(&MEMBERS),
        InputFormat::Tar,
        [OutputFormat::Zip, OutputFormat::TarGz],
    );
}

#[test]
fn tar_gz_entries_survive_repacking() {
    check(
        "a.tar.gz",
        &gzipped(&tar_of(&MEMBERS)),
        InputFormat::TarGz,
        [OutputFormat::Zip, OutputFormat::Tar],
    );
}

fn jpeg(width: u32) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::new(width, 4))
        .write_to(&mut bytes, image::ImageFormat::Jpeg)
        .expect("JPEG");
    bytes.into_inner()
}

fn pdf_pages(input: &Path) -> usize {
    let (_dir, output) = converted_file(input, OutputFormat::Pdf);
    let written = inspect(&output, None).expect("inspect output");
    written.pdf.expect("PDF").pages
}

#[test]
fn cbz_pictures_become_one_page_each() {
    let (one, two, three) = (jpeg(3), jpeg(5), jpeg(7));
    let (_dir, input) = file(
        "a.cbz",
        &zip_of(&[("1.jpg", &one), ("2.jpg", &two), ("3.jpg", &three)]),
    );
    assert_eq!(pdf_pages(&input), 3);
}

#[test]
fn inspect_reads_a_cbz_that_convert_reads() {
    let one = jpeg(3);
    let (_dir, input) = file("a.cbz", &zip_of(&[("1.jpg", &one)]));
    assert_eq!(pdf_pages(&input), 1);
    let (format, reported) = described(&input);
    assert_eq!(format, InputFormat::Cbz);
    assert_eq!(reported.entries, 1);
}

#[test]
fn inspect_reads_a_cb7_that_convert_reads() {
    let (one, two) = (jpeg(3), jpeg(5));
    let (dir, zip) = file(
        "a.zip",
        &zip_of(&[("1.jpg", &one), ("2.jpg", &two), ("notes.txt", b"left out")]),
    );
    let input = dir.path().join("a.cb7");
    let (_out, packed) = converted_file(&zip, OutputFormat::SevenZ);
    std::fs::rename(packed, &input).expect("rename");
    assert_eq!(pdf_pages(&input), 2);
    let (format, reported) = described(&input);
    assert_eq!(format, InputFormat::Cb7);
    assert_eq!(reported.entries, 3);
}

#[test]
fn a_tar_named_as_a_comic_is_refused_by_inspect_and_convert_alike() {
    let (dir, input) = file("a.cbz", &tar_of(&MEMBERS));
    let options = ConvertOptions {
        to: OutputFormat::Pdf,
        ..Default::default()
    };
    let converted = convert(&input, &dir.path().join("out.pdf"), &options, |_| {});
    let refusal = converted.expect_err("convert refuses").to_string();
    assert!(refusal.contains("not a ZIP or 7z archive"), "{refusal}");
    let inspected = inspect(&input, None).expect_err("inspect refuses");
    assert_eq!(inspected.to_string(), refusal);
}
