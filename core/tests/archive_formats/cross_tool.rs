#![cfg(unix)]

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Stdio};

use iqleb_core::archive::{ArchiveFormat, ArchiveOptions};

use super::codecs::{archive_level, Codec, CODECS};
use super::raw::crc32;
use super::support::{
    convert, file_bodies, level, read_all, sample_bodies, sample_zip, Listed, Tar,
};

const REQUIRE_VARIABLE: &str = "IQLEB_REQUIRE_CROSS_TOOLS";

const PYTHON_LISTING: &str = r#"
import json, sys, tarfile, zipfile, zlib
path, kind = sys.argv[1], sys.argv[2]
out = {}
if kind == "zip":
    with zipfile.ZipFile(path) as z:
        assert z.testzip() is None
        for info in z.infolist():
            out[info.filename] = [info.file_size, zlib.crc32(z.read(info)) & 0xffffffff]
else:
    with tarfile.open(path) as t:
        for member in t:
            data = t.extractfile(member).read() if member.isfile() else b""
            out[member.name] = [len(data), zlib.crc32(data) & 0xffffffff]
print(json.dumps(out))
"#;

fn available(program: &str, arg: &str) -> bool {
    let found = Command::new(program)
        .arg(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    assert!(
        found || std::env::var_os(REQUIRE_VARIABLE).is_none(),
        "{program} is required by {REQUIRE_VARIABLE}"
    );
    if !found {
        eprintln!("skipped: {program} is not installed");
    }
    found
}

fn succeeds(program: &str, args: &[&str]) -> String {
    String::from_utf8_lossy(&bytes_of(program, args)).into_owned()
}

fn python_listing(path: &Path, kind: &str) -> BTreeMap<String, (u64, u64)> {
    let text = succeeds(
        "python3",
        &["-I", "-c", PYTHON_LISTING, path.to_str().unwrap(), kind],
    );
    serde_json::from_str(text.trim()).unwrap()
}

fn expected() -> BTreeMap<String, (u64, u64)> {
    sample_bodies()
        .into_iter()
        .map(|(name, body)| {
            (
                name.to_string(),
                (body.len() as u64, u64::from(crc32(&body))),
            )
        })
        .collect()
}

fn files_only(listing: BTreeMap<String, (u64, u64)>) -> BTreeMap<String, (u64, u64)> {
    let wanted = expected();
    listing
        .into_iter()
        .filter(|(name, _)| wanted.contains_key(name))
        .collect()
}

fn check_zip(path: &Path) {
    let path_text = path.to_str().unwrap();
    assert!(succeeds("unzip", &["-t", path_text]).contains("No errors detected"));
    let names = succeeds("unzip", &["-Z1", path_text]);
    assert!(names.lines().any(|line| line == "stored.bin"), "{names}");
    assert_eq!(files_only(python_listing(path, "zip")), expected());
}

fn check_tar(path: &Path) {
    let path_text = path.to_str().unwrap();
    let names = succeeds("tar", &["-tf", path_text]);
    assert!(names.lines().any(|line| line == "stored.bin"), "{names}");
    let verbose = succeeds("tar", &["-tvf", path_text]);
    assert!(verbose.contains("link -> docs/readme.txt"), "{verbose}");
    assert_eq!(files_only(python_listing(path, "tar")), expected());
    assert_eq!(
        succeeds("tar", &["-xOf", path_text, "docs/readme.txt"]).into_bytes(),
        b"hello archive\n".repeat(500)
    );
}

fn sample_tar(path: &Path) {
    let mut tar = Tar::default();
    tar.entry("docs/", b'5', "")
        .file("docs/readme.txt", &b"hello archive\n".repeat(500))
        .file("stored.bin", &(0..=255).collect::<Vec<u8>>())
        .file("caf\u{e9}.txt", b"nfc")
        .file("cafe\u{301}.txt", b"nfd")
        .file("empty", b"")
        .entry("link", b'2', "docs/readme.txt");
    std::fs::write(path, tar.finish()).unwrap();
}

#[test]
fn every_output_lists_and_tests_clean_with_independent_tools() {
    if !(available("unzip", "-v") && available("tar", "--version") && available("python3", "-V")) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("source.zip");
    sample_zip(&zip);
    let tar = dir.path().join("source.tar");
    sample_tar(&tar);
    for (source, label) in [(&zip, "zip"), (&tar, "tar")] {
        for (target, ext) in [
            (ArchiveFormat::Zip, "zip"),
            (ArchiveFormat::Tar, "tar"),
            (ArchiveFormat::TarGz, "tgz"),
        ] {
            if label == ext {
                continue;
            }
            let output = dir.path().join(format!("{label}-to.{ext}"));
            let options = if ext == "tar" {
                ArchiveOptions::default()
            } else {
                level(6)
            };
            convert(source, &output, target, &options)
                .unwrap_or_else(|failure| panic!("{label} to {ext}: {}", failure.message));
            if ext == "zip" {
                check_zip(&output);
            } else {
                check_tar(&output);
            }
        }
    }
}

fn bytes_of(program: &str, args: &[&str]) -> Vec<u8> {
    let output = Command::new(program)
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{program} {args:?}: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn bodies(path: &Path, format: ArchiveFormat) -> Vec<(String, Vec<u8>)> {
    file_bodies(&read_all(path, format).unwrap())
}

fn fixture(kind: &str, name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(kind)
        .join(name)
}

#[test]
fn seven_zip_and_bsdtar_list_test_and_extract_every_output_identically() {
    if !(available("7z", "i") && available("bsdtar", "--version")) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("source.zip");
    sample_zip(&zip);
    let expected: Vec<(String, Vec<u8>)> = sample_bodies()
        .into_iter()
        .map(|(name, body)| (name.to_string(), body))
        .collect();
    for (target, ext) in [
        (ArchiveFormat::Zip, "zip"),
        (ArchiveFormat::Tar, "tar"),
        (ArchiveFormat::TarGz, "tgz"),
        (ArchiveFormat::SevenZ, "7z"),
    ] {
        let output = dir.path().join(format!("out.{ext}"));
        let options = if ext == "tar" {
            ArchiveOptions::default()
        } else {
            level(6)
        };
        convert(&zip, &output, target, &options)
            .unwrap_or_else(|failure| panic!("zip to {ext}: {}", failure.message));
        let path = output.to_str().unwrap();
        let mut test_arguments = vec!["t", path];
        if ext == "tar" && succeeds("7z", &["i"]).contains("p7zip") {
            test_arguments.push("-x!link");
        }
        let tested = succeeds("7z", &test_arguments);
        assert!(tested.contains("Everything is Ok"), "{ext}: {tested}");
        let listing = succeeds("7z", &["l", "-ba", "-slt", path]);
        let listed: Vec<&str> = listing
            .lines()
            .filter_map(|line| line.strip_prefix("Path = "))
            .collect();
        if ext == "tgz" {
            assert_eq!(listed.len(), 1, "{ext}: {listing}");
        } else {
            for (name, _) in expected.iter().filter(|(name, _)| name.is_ascii()) {
                assert!(
                    listed.contains(&name.as_str()),
                    "7z l {ext} {name}: {listing}"
                );
            }
        }
        for (name, body) in expected.iter().filter(|(name, _)| name.is_ascii()) {
            if ext != "tgz" {
                assert_eq!(
                    &bytes_of("7z", &["x", "-so", path, name.as_str()]),
                    body,
                    "7z {ext} {name}"
                );
            }
            assert_eq!(
                &bytes_of("bsdtar", &["-xOf", path, name.as_str()]),
                body,
                "bsdtar {ext} {name}"
            );
        }
        if ext == "tgz" {
            succeeds("gzip", &["-t", path]);
        }
    }
}

#[test]
fn bsdtar_reads_the_attributes_iqleb_writes() {
    if !available("bsdtar", "--version") {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let source = fixture("archives/linux", "bsdtar-xattr.tar");
    let ours = dir.path().join("ours.tar.gz");
    convert(&source, &ours, ArchiveFormat::TarGz, &level(6)).unwrap();
    let copy = dir.path().join("copy.tar");
    succeeds(
        "bsdtar",
        &[
            "-cf",
            copy.to_str().unwrap(),
            "--format",
            "pax",
            &format!("@{}", ours.display()),
        ],
    );
    let copied = read_all(&copy, ArchiveFormat::Tar).unwrap();
    let original = read_all(&source, ArchiveFormat::Tar).unwrap();
    assert_eq!(copied.len(), original.len());
    for (copied, original) in copied.iter().zip(&original) {
        assert_eq!(copied.entry.name, original.entry.name);
        let sorted = |xattrs: &[(Vec<u8>, Vec<u8>)]| {
            let mut xattrs = xattrs.to_vec();
            xattrs.sort();
            xattrs.dedup();
            xattrs
        };
        assert_eq!(sorted(&copied.entry.xattrs), sorted(&original.entry.xattrs));
    }
}

#[test]
fn cabinet_iso_and_gzip_fixtures_read_the_same_as_their_independent_tools() {
    if !(available("cabextract", "--version")
        && available("7z", "i")
        && available("gzip", "--version"))
    {
        return;
    }
    for name in ["stored.cab", "mszip.cab"] {
        let path = fixture("cab", name);
        let ours: Vec<u8> = bodies(&path, ArchiveFormat::Cab)
            .into_iter()
            .flat_map(|(_, body)| body)
            .collect();
        let theirs = bytes_of("cabextract", &["-p", path.to_str().unwrap()]);
        assert!(!ours.is_empty() && ours == theirs, "{name}");
    }
    for name in [
        "plain.iso",
        "joliet.iso",
        "rock-ridge.iso",
        "rock-ridge-joliet.iso",
    ] {
        let path = fixture("iso", name);
        let files = bodies(&path, ArchiveFormat::Iso);
        assert!(!files.is_empty(), "{name}");
        for (entry, body) in files.into_iter().filter(|(entry, _)| entry.is_ascii()) {
            let theirs = bytes_of("7z", &["x", "-so", path.to_str().unwrap(), entry.as_str()]);
            assert_eq!(theirs, body, "{name} {entry}");
        }
    }
    for name in [
        "gzip-named.csv.gz",
        "gzip-two-members.gz",
        "pigz-named.csv.gz",
    ] {
        let path = fixture("gzip", name);
        let ours: Vec<u8> = bodies(&path, ArchiveFormat::Gzip)
            .into_iter()
            .flat_map(|(_, body)| body)
            .collect();
        let theirs = bytes_of("gzip", &["-dc", path.to_str().unwrap()]);
        assert!(!ours.is_empty() && ours == theirs, "{name}");
    }
}

fn program(codec: Codec) -> &'static str {
    match codec {
        Codec::Zstd => "zstd",
        Codec::Xz => "xz",
        Codec::Bzip2 => "bzip2",
        Codec::Lz4 => "lz4",
    }
}

fn tar_filter(codec: Codec) -> Option<&'static str> {
    match codec {
        Codec::Zstd => Some("--zstd"),
        Codec::Xz => Some("-J"),
        Codec::Bzip2 => Some("-j"),
        Codec::Lz4 => None,
    }
}

fn readme() -> Vec<u8> {
    b"hello archive\n".repeat(500)
}

fn options_at(format: ArchiveFormat, at: u32) -> ArchiveOptions {
    ArchiveOptions {
        level: archive_level(format).map(|_| at),
        fail_on_loss: false,
    }
}

#[test]
fn compressed_outputs_test_clean_with_their_own_tool_and_tar_with_that_filter() {
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("source.zip");
    sample_zip(&zip);
    let mut one = Tar::default();
    one.file("readme.txt", &readme());
    let single_source = dir.path().join("one.tar");
    std::fs::write(&single_source, one.finish()).unwrap();
    for codec in CODECS {
        let tool = program(codec);
        if !available(tool, "--version") {
            continue;
        }
        for at in [1, 9] {
            let single = codec.single();
            let output = dir
                .path()
                .join(format!("single-{at}.{}", codec.extension()));
            convert(&single_source, &output, single, &options_at(single, at))
                .unwrap_or_else(|failure| panic!("{tool} at {at}: {}", failure.message));
            let path = output.to_str().unwrap();
            succeeds(tool, &["-t", path]);
            assert_eq!(bytes_of(tool, &["-dc", path]), readme(), "{tool} at {at}");
            let (Some(extension), Some(filter)) = (codec.tar_extension(), tar_filter(codec)) else {
                continue;
            };
            if !available("tar", "--version") {
                continue;
            }
            let tarred = codec.tarred().unwrap();
            let archive = dir.path().join(format!("tree-{at}.{extension}"));
            convert(&zip, &archive, tarred, &options_at(tarred, at)).unwrap_or_else(|failure| {
                panic!("zip to {extension} at {at}: {}", failure.message)
            });
            let path = archive.to_str().unwrap();
            succeeds(tool, &["-t", path]);
            let names = succeeds("tar", &[filter, "-tf", path]);
            assert!(names.lines().any(|line| line == "stored.bin"), "{names}");
            let verbose = succeeds("tar", &[filter, "-tvf", path]);
            assert!(verbose.contains("link -> docs/readme.txt"), "{verbose}");
            assert_eq!(
                succeeds("tar", &[filter, "-xOf", path, "docs/readme.txt"]).into_bytes(),
                readme(),
                "{extension} at {at}"
            );
            if codec != Codec::Zstd && available("python3", "-V") {
                assert_eq!(files_only(python_listing(&archive, "tar")), expected());
            }
        }
    }
}

fn shape(listed: &[Listed]) -> Vec<(Vec<u8>, String, Vec<u8>)> {
    listed
        .iter()
        .map(|item| {
            (
                item.entry.name.clone(),
                format!("{:?}", item.entry.kind),
                item.body.clone(),
            )
        })
        .collect()
}

#[test]
fn streams_made_by_each_tool_at_each_level_read_back_identically() {
    let dir = tempfile::tempdir().unwrap();
    let body = readme();
    let plain = dir.path().join("body.txt");
    std::fs::write(&plain, &body).unwrap();
    let mut tar = Tar::default();
    tar.entry("docs/", b'5', "")
        .file("docs/readme.txt", &body)
        .file("stored.bin", &(0..=255).collect::<Vec<u8>>())
        .entry("link", b'2', "docs/readme.txt");
    let tar_bytes = tar.finish();
    let tar_path = dir.path().join("tree.tar");
    std::fs::write(&tar_path, &tar_bytes).unwrap();
    let expected_entries = shape(&read_all(&tar_path, ArchiveFormat::Tar).unwrap());
    for (codec, levels) in [
        (Codec::Zstd, ["-1", "-3", "-19"].as_slice()),
        (Codec::Xz, ["-0", "-6", "-9e"].as_slice()),
        (Codec::Bzip2, ["-1", "-9"].as_slice()),
        (Codec::Lz4, ["-1", "-9"].as_slice()),
    ] {
        let tool = program(codec);
        if !available(tool, "--version") {
            continue;
        }
        for flag in levels {
            let single = dir.path().join(format!("body.{}", codec.extension()));
            std::fs::write(
                &single,
                bytes_of(tool, &["-c", flag, plain.to_str().unwrap()]),
            )
            .unwrap();
            let read = read_all(&single, codec.single()).unwrap();
            assert_eq!(read.len(), 1, "{tool} {flag}");
            assert_eq!(read[0].body, body, "{tool} {flag}");
            let Some(extension) = codec.tar_extension() else {
                continue;
            };
            let tarred = dir.path().join(format!("tree.{extension}"));
            std::fs::write(
                &tarred,
                bytes_of(tool, &["-c", flag, tar_path.to_str().unwrap()]),
            )
            .unwrap();
            let read = shape(&read_all(&tarred, codec.tarred().unwrap()).unwrap());
            assert_eq!(read, expected_entries, "{tool} {flag}");
        }
    }
}
