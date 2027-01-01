use iqleb_core::archive::{ArchiveFormat, ArchiveOptions};

use super::support::{convert, gzip, list, names, Failure, Tar};

const CODE: &str = "archive-data-after-end";

fn tar_of(name: &str) -> Vec<u8> {
    let mut tar = Tar::default();
    tar.file(name, b"abc");
    tar.finish()
}

fn joined() -> Vec<u8> {
    [tar_of("p.txt"), tar_of("q.txt")].concat()
}

fn converted(name: &str, bytes: &[u8], fail_on_loss: bool) -> Result<Vec<String>, Failure> {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(name);
    let output = dir.path().join("out.zip");
    std::fs::write(&input, bytes).unwrap();
    let options = ArchiveOptions {
        level: None,
        fail_on_loss,
    };
    let report = convert(&input, &output, ArchiveFormat::Zip, &options);
    assert_eq!(output.exists(), report.is_ok());
    let report = report?;
    assert_eq!(names(&list(&output)), ["p.txt"]);
    Ok(report
        .notes
        .iter()
        .filter(|note| note.code() == CODE)
        .map(|note| note.text())
        .collect())
}

#[test]
fn a_second_archive_after_the_end_marker_raises_a_note() {
    for (name, bytes) in [("in.tar", joined()), ("in.tar.gz", gzip(&joined()))] {
        let notes = converted(name, &bytes, false).unwrap();
        assert_eq!(notes.len(), 1, "{name}");
        assert!(notes[0].contains("end marker"), "{}", notes[0]);
    }
}

#[test]
fn data_after_the_end_marker_is_a_loss_that_fail_on_loss_refuses() {
    for (name, bytes) in [("in.tar", joined()), ("in.tar.gz", gzip(&joined()))] {
        let failure = converted(name, &bytes, true).unwrap_err();
        assert!(failure.message.contains(CODE), "{name}: {failure:?}");
    }
}

#[test]
fn a_single_byte_far_after_the_end_marker_raises_a_note() {
    let mut bytes = tar_of("p.txt");
    bytes.resize(bytes.len() + 200_000, 0);
    bytes.push(b'x');
    assert_eq!(converted("in.tar", &bytes, false).unwrap().len(), 1);
}

#[test]
fn zero_padding_after_the_end_marker_raises_no_note() {
    let mut bytes = tar_of("p.txt");
    for padding in [0, 1, 512, 10_240, 200_000] {
        bytes.resize(bytes.len() + padding, 0);
        for (name, bytes) in [("in.tar", bytes.clone()), ("in.tar.gz", gzip(&bytes))] {
            let notes = converted(name, &bytes, false).unwrap();
            assert_eq!(notes, Vec::<String>::new(), "{name} {padding}");
        }
    }
}
