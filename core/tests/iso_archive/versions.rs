use iqleb_core::archive::ArchiveFormat;

use super::support::{file, joliet, list_output, repack_to, write, Failure, Image, Node};

const BODIES: [&[u8]; 3] = [b"first", b"second", b"third"];

fn as_tar(image: &Image) -> Result<Vec<(String, Vec<u8>)>, Failure> {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.tar");
    let input = write(dir.path(), "v.iso", &image.bytes());
    let report = repack_to(&input, &output, ArchiveFormat::Tar)?;
    assert!(report.notes.iter().all(|note| !note.is_loss()));
    let listed = list_output(&output).into_iter();
    Ok(listed.map(|item| (item.name(), item.body)).collect())
}

fn nodes(names: &[&str]) -> Vec<Node> {
    (19..)
        .zip(names.iter().zip(BODIES))
        .map(|(lba, (name, body))| file(name, lba, body.len() as u32))
        .collect()
}

fn image(nodes: &[Node]) -> Image {
    let mut image = Image::new(nodes, 18);
    for (lba, body) in (19..).zip(BODIES) {
        image.put(lba, body.to_vec());
    }
    image
}

fn expected(names: [&str; 3]) -> Vec<(String, Vec<u8>)> {
    let pairs = names.iter().zip(BODIES);
    pairs
        .map(|(name, body)| (name.to_string(), body.to_vec()))
        .collect()
}

#[test]
fn older_versions_keep_their_suffix() {
    let versions = image(&nodes(&["A.TXT;12", "A.TXT;2", "A.TXT;1"]));
    assert_eq!(
        as_tar(&versions).unwrap(),
        expected(["A.TXT", "A.TXT;2", "A.TXT;1"])
    );
    let separate = image(&nodes(&["A.TXT;2", "B.;2", "B.;1"]));
    assert_eq!(as_tar(&separate).unwrap(), expected(["A.TXT", "B", "B;1"]));
}

#[test]
fn older_versions_of_a_joliet_name_keep_their_suffix() {
    let mut children = nodes(&["", "", ""]);
    for (node, name) in children.iter_mut().zip(["é.txt;3", "é.txt;1", "z.txt;1"]) {
        node.name = joliet(name);
    }
    let mut image = image(&children);
    let mut descriptor = image.sectors[16].clone();
    descriptor[0] = 2;
    descriptor[88..91].copy_from_slice(b"%/E");
    image.put(17, descriptor);
    assert_eq!(
        as_tar(&image).unwrap(),
        expected(["é.txt", "é.txt;1", "z.txt"])
    );
}

#[test]
fn one_version_listed_twice_refuses() {
    for names in [["A.TXT;1", "A.TXT;1"], ["A.TXT;1", "A.TXT;2"]] {
        let failure = as_tar(&image(&nodes(&names))).unwrap_err();
        assert_eq!(failure.kind, "archive-name-duplicate");
    }
}

#[test]
fn folders_have_no_versions() {
    let mut children = nodes(&["SUB;2", "SUB;1"]);
    for node in &mut children {
        node.directory = true;
        node.size = 2048;
    }
    let mut image = image(&children);
    image.directory(19, 18, &[]);
    image.directory(20, 18, &[]);
    let failure = as_tar(&image).unwrap_err();
    assert_eq!(failure.kind, "archive-name-duplicate");
}

#[test]
fn an_associated_file_is_not_taken_for_a_version() {
    for names in [["A.TXT;1", "A.TXT;1"], ["A.TXT;2", "A.TXT;1"]] {
        for associated in 0..2 {
            let mut children = nodes(&names);
            children[associated].flags = 0x04;
            let failure = as_tar(&image(&children)).unwrap_err();
            assert_eq!(failure.kind, "archive-name-duplicate");
        }
    }
}
