use std::path::{Path, PathBuf};

use iqleb_core::{convert, ConvertOptions, ConvertReport, IqlebError, OutputFormat};

use super::support::{file, fixture, write, Image};

const BRIDGE: &str = "windows/imapi-udf-bridge.iso";
const NOTE: &str = "Read only the image's ISO 9660 files. It also holds a UDF file system, which Iqleb does not read and which may hold other files.";

fn stub(dir: &Path, name: &str, after_terminator: &[&[u8; 5]]) -> PathBuf {
    let mut image = Image::new(&[file("README.TXT;1", 27, 4)], 26);
    for (sector, marker) in (18..).zip(after_terminator) {
        image.put(sector, [&[0], marker.as_slice(), &[1]].concat());
    }
    image.put(27, b"stub".to_vec());
    write(dir, name, &image.bytes())
}

fn zipped(input: &Path, output: &Path, fail_on_loss: bool) -> Result<ConvertReport, IqlebError> {
    let options = ConvertOptions {
        to: OutputFormat::Zip,
        fail_on_loss,
        ..ConvertOptions::default()
    };
    convert(input, output, &options, |_| {})
}

fn udf_notes(report: &ConvertReport) -> Vec<&str> {
    let notes = report.notes.iter().map(String::as_str);
    notes.filter(|text| text.contains("UDF")).collect()
}

#[test]
fn an_image_with_a_udf_file_system_says_that_only_its_iso_9660_files_were_read() {
    let dir = tempfile::tempdir().unwrap();
    let udf_2 = stub(dir.path(), "nsr02.iso", &[b"BEA01", b"NSR02", b"TEA01"]);
    let udf_3 = stub(dir.path(), "nsr03.iso", &[b"BEA01", b"NSR03", b"TEA01"]);
    let boot = stub(dir.path(), "boot.iso", &[b"BEA01", b"BOOT2", b"NSR03"]);
    let ended_twice = stub(dir.path(), "cd001.iso", &[b"CD001", b"BEA01", b"NSR02"]);
    for input in [udf_2, udf_3, boot, ended_twice, fixture(BRIDGE)] {
        let report = zipped(&input, &dir.path().join("out.zip"), false).unwrap();
        assert_eq!(udf_notes(&report), [NOTE], "{}", input.display());
    }
}

#[test]
fn fail_on_loss_refuses_an_image_with_a_udf_file_system_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let hand_built = stub(dir.path(), "stub.iso", &[b"BEA01", b"NSR02", b"TEA01"]);
    for input in [hand_built, fixture(BRIDGE)] {
        let output = dir.path().join("strict.zip");
        let error = zipped(&input, &output, true).unwrap_err().to_string();
        assert!(error.contains("archiveUdfNotRead"), "{error}");
        assert!(!output.exists());
    }
}

#[test]
fn an_image_without_a_udf_file_system_gives_no_such_note() {
    let dir = tempfile::tempdir().unwrap();
    let unmarked = stub(dir.path(), "plain.iso", &[]);
    let file_data = stub(dir.path(), "data.iso", &[b"other", b"BEA01", b"NSR02"]);
    let no_file_system = stub(dir.path(), "empty.iso", &[b"BEA01", b"TEA01"]);
    let joliet = fixture("windows/imapi-joliet.iso");
    for input in [unmarked, file_data, no_file_system, joliet] {
        let report = zipped(&input, &dir.path().join("out.zip"), false).unwrap();
        assert!(udf_notes(&report).is_empty(), "{}", input.display());
    }
}

#[test]
fn a_joliet_descriptor_after_the_terminator_is_not_used() {
    let mut image = Image::new(&[file("README.TXT;1", 27, 4)], 26);
    let mut joliet = image.sectors[16].clone();
    joliet[0] = 2;
    joliet[88..91].copy_from_slice(b"%/E");
    image.put(18, joliet);
    image.put(27, b"stub".to_vec());
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "late.iso", &image.bytes());
    let report = zipped(&input, &dir.path().join("out.zip"), true).unwrap();
    assert_eq!(
        report.notes,
        ["Read entry names from the image's ISO 9660 names, the best set it holds."]
    );
}
