use iqleb_core::archive::{open_reader, ArchiveFormat, EntryReader};

use super::support::{both, dir_record, dot, file, joliet, with_system_use, write, Image, Node};

const SHARING: &[u8] = b"SP\x07\x01\xbe\xef\x00";
const APPLE: &[u8] = b"AA\x0e\x02TEXTttxt\x00\x00";
const LONG_NAME: &[u8] = b"NM\x12\x01\x00rock ridge.md";
const AREA: u32 = 21;

fn image(root_fields: &[u8], file_fields: &[u8], area: &[u8]) -> Image {
    let mut image = Image::new(&[], 19);
    let mut descriptor = image.sectors[16].clone();
    descriptor[0] = 2;
    descriptor[88..91].copy_from_slice(b"%/E");
    descriptor[158..162].copy_from_slice(&20_u32.to_le_bytes());
    let terminator = image.sectors[17].clone();
    image.put(17, descriptor);
    image.put(18, terminator);
    let primary = [
        with_system_use(dot(19, 2048, 0), &[SHARING, root_fields].concat()),
        dot(19, 2048, 1),
        with_system_use(dir_record(&file("LONGNA~1.TXT;1", 22, 4)), file_fields),
    ];
    image.put(19, primary.concat());
    let long = Node {
        name: joliet("Long name é.txt"),
        ..file("", 22, 4)
    };
    image.directory(20, 20, &[long]);
    image.put(AREA, area.to_vec());
    image.put(22, b"data".to_vec());
    image
}

fn name_and_note(image: &Image) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "n.iso", &image.bytes());
    let mut reader = open_reader(ArchiveFormat::Iso, &path).unwrap();
    let entry = reader.next_entry().unwrap().unwrap();
    let name = String::from_utf8(entry.name).unwrap();
    (name, reader.notes()[0].text())
}

fn continued(length: usize) -> Vec<u8> {
    [
        &b"CE\x1c\x01"[..],
        &[AREA, 0, length as u32].map(both).concat(),
    ]
    .concat()
}

fn extension(name: &[u8]) -> Vec<u8> {
    let length = name.len() as u8;
    [&[b'E', b'R', 8 + length, 1, length, 0, 0, 1], name].concat()
}

#[test]
fn joliet_names_are_used_when_the_sharing_marker_announces_no_rock_ridge() {
    for root in [Vec::new(), extension(b"OTHER_EXT")] {
        let (name, note) = name_and_note(&image(&root, APPLE, b""));
        assert_eq!(name, "Long name é.txt");
        assert!(note.contains("Joliet"), "{note}");
    }
}

#[test]
fn rock_ridge_announced_by_any_of_its_fields_is_preferred() {
    let mode = [&b"PX\x24\x01"[..], &[0; 32]].concat();
    let known = extension(b"IEEE_P1282");
    for root in [
        mode,
        extension(b"RRIP_1991A"),
        known,
        b"RR\x05\x01\x89".to_vec(),
    ] {
        let (name, note) = name_and_note(&image(&root, LONG_NAME, b""));
        assert_eq!(name, "rock ridge.md");
        assert!(note.contains("Rock Ridge"), "{note}");
    }
}

#[test]
fn rock_ridge_announced_in_a_continuation_area_is_preferred() {
    let area = extension(b"RRIP_1991A");
    let (name, _) = name_and_note(&image(&continued(area.len()), LONG_NAME, &area));
    assert_eq!(name, "rock ridge.md");
}
