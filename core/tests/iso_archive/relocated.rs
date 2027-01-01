use iqleb_core::archive::{open_reader, ArchiveFormat, EntryReader};

use super::support::{
    both, dir_record, dot, file, folder, read_all, with_system_use, write, Image, Node,
};

const HOLDER: u32 = 19;
const DEEP: u32 = 20;
const TREE: u32 = 21;
const BODY: u32 = 22;

fn named(node: &Node, name: &str, fields: &[&[u8]]) -> Vec<u8> {
    let head = [b'N', b'M', 5 + name.len() as u8, 1, 0];
    with_system_use(
        dir_record(node),
        &[&head[..], name.as_bytes(), &fields.concat()].concat(),
    )
}

fn directory(lba: u32, records: &[Vec<u8>]) -> Vec<u8> {
    let own = with_system_use(dot(lba, 2048, 0), b"SP\x07\x01\xbe\xef\x00");
    [own, dot(18, 2048, 1), records.concat()].concat()
}

fn names(holder: &str, held: &[Vec<u8>], linked: bool) -> Vec<String> {
    let link = [&b"CL\x0c\x01"[..], &both(DEEP)].concat();
    let mut image = Image::new(&[], 18);
    let root = [
        named(&folder("RR_MOVED", HOLDER), holder, &[]),
        named(&folder("TREE", TREE), "tree", &[]),
    ];
    image.put(18, directory(18, &root));
    image.put(HOLDER, directory(HOLDER, held));
    image.put(
        DEEP,
        directory(DEEP, &[named(&file("F.;1", BODY, 2), "f", &[])]),
    );
    let below = [named(&file("DEEP.;1", 0, 0), "deep", &[&link])];
    let below = if linked { &below[..] } else { &[] };
    image.put(TREE, directory(TREE, below));
    image.put(BODY, b"hi".to_vec());
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "r.iso", &image.bytes());
    let names: Vec<_> = read_all(&path).unwrap().iter().map(|e| e.name()).collect();
    let reader = open_reader(ArchiveFormat::Iso, &path).unwrap();
    assert_eq!(
        reader.container().declared_entries,
        Some(names.len() as u64)
    );
    names
}

fn moved() -> Vec<u8> {
    named(&folder("DEEP", DEEP), "deep", &[b"RE\x04\x01"])
}

#[test]
fn the_holder_of_relocated_directories_is_left_out() {
    for holder in ["rr_moved", ".rr_moved"] {
        assert_eq!(
            names(holder, &[moved()], true),
            ["tree", "tree/deep", "tree/deep/f"]
        );
    }
}

#[test]
fn a_holder_with_anything_else_in_it_stays() {
    let own = named(&file("OWN.;1", BODY, 2), "own", &[]);
    assert_eq!(
        names("rr_moved", &[moved(), own], true),
        [
            "rr_moved",
            "rr_moved/own",
            "tree",
            "tree/deep",
            "tree/deep/f"
        ]
    );
    assert_eq!(names("rr_moved", &[], false), ["rr_moved", "tree"]);
}

#[test]
fn a_folder_with_another_name_stays() {
    assert_eq!(
        names("moved", &[moved()], true),
        ["moved", "tree", "tree/deep", "tree/deep/f"]
    );
}
