use iqleb_core::archive::{ArchiveFormat, ArchiveOptions, EntryKind};

use super::raw::{Member, RawZip};
use super::support::{convert, find_all, list, Listed};

fn as_tar(member: Member) -> (Vec<u8>, Listed) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.zip");
    std::fs::write(&input, RawZip::with(vec![member]).build()).unwrap();
    let output = dir.path().join("out.tar");
    let options = ArchiveOptions::default();
    convert(&input, &output, ArchiveFormat::Tar, &options).unwrap();
    (std::fs::read(&output).unwrap(), list(&output).remove(0))
}

fn record(key: &str, value: &str) -> Vec<u8> {
    let rest = format!(" {key}={value}\n");
    format!("{}{rest}", rest.len() + 2).into_bytes()
}

#[test]
fn a_utf8_file_name_is_written_in_a_path_record_and_in_the_header() {
    let name = "\u{dc}bersicht \u{65e5}\u{672c}.txt";
    let (bytes, listed) = as_tar(Member::stored(name.as_bytes(), b"x"));
    assert_eq!(bytes[156], b'x');
    assert!(bytes[512..].starts_with(&record("path", name)));
    assert!(bytes[1024..].starts_with(name.as_bytes()));
    assert_eq!(listed.entry.name, name.as_bytes());
    assert_eq!(listed.body, b"x");
}

#[test]
fn a_utf8_folder_name_keeps_its_slash_in_the_path_record() {
    let (bytes, listed) = as_tar(Member::stored("\u{fc}n\u{ef}/".as_bytes(), b""));
    assert!(bytes[512..].starts_with(&record("path", "\u{fc}n\u{ef}/")));
    assert_eq!(listed.entry.kind, EntryKind::Directory);
}

#[test]
fn a_utf8_link_target_is_written_in_a_linkpath_record() {
    let target = "\u{fc}bersicht.txt";
    let (bytes, listed) = as_tar(Member::symlink(b"link", target.as_bytes()));
    assert!(bytes[512..].starts_with(&record("linkpath", target)));
    assert!(find_all(&bytes, b" path=").is_empty());
    assert_eq!(
        listed.entry.kind,
        EntryKind::Symlink {
            target: target.as_bytes().to_vec()
        }
    );
}

#[test]
fn a_long_utf8_name_gets_one_path_record() {
    let name = "\u{e9}".repeat(120);
    let (bytes, listed) = as_tar(Member::stored(name.as_bytes(), b"x"));
    assert_eq!(find_all(&bytes, b" path=").len(), 1);
    assert_eq!(listed.entry.name, name.as_bytes());
}

#[test]
fn ascii_names_and_names_that_are_not_utf8_get_no_record() {
    for name in [&b"plain.txt"[..], b"caf\x82.txt"] {
        let (bytes, listed) = as_tar(Member::stored(name, b"x"));
        assert_eq!(bytes[156], b'0');
        assert_eq!(bytes.len(), 4 * 512);
        assert_eq!(listed.entry.name, name);
    }
}
