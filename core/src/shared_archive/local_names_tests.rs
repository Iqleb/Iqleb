use super::*;
use std::io::Write;

fn package() -> Vec<u8> {
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
    for (name, body) in [("a.xml", "<a/>"), ("b.xml", "<b/>")] {
        zip.start_file(name, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn find(bytes: &[u8], needle: &[u8]) -> usize {
    bytes
        .windows(needle.len())
        .position(|window| window == needle)
        .unwrap()
}

fn second(bytes: &[u8], needle: &[u8]) -> usize {
    let after = find(bytes, needle) + needle.len();
    after + find(&bytes[after..], needle)
}

fn verdict(bytes: &[u8]) -> io::Result<bool> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.zip");
    std::fs::write(&path, bytes).unwrap();
    local_names_agree(&mut open(&path).unwrap())
}

#[test]
fn matching_names_agree() {
    assert!(verdict(&package()).unwrap());
}

#[test]
fn a_local_name_that_differs_from_the_central_name_disagrees() {
    for member in [b"a.xml".as_slice(), b"b.xml".as_slice()] {
        for offset in [0, member.len() - 1] {
            let mut bytes = package();
            let at = find(&bytes, member) + offset;
            bytes[at] = b'#';
            assert!(!verdict(&bytes).unwrap(), "{member:?} +{offset}");
        }
    }
}

#[test]
fn a_local_name_of_another_length_disagrees() {
    let mut bytes = package();
    let at = find(&bytes, b"PK\x03\x04");
    bytes[at + 26] += 1;
    assert!(!verdict(&bytes).unwrap());
}

#[test]
fn a_damaged_local_signature_disagrees() {
    let mut bytes = package();
    let at = find(&bytes, b"PK\x03\x04");
    bytes[at] = b'Q';
    assert!(!verdict(&bytes).unwrap());
}

#[test]
fn a_local_header_offset_past_the_end_of_the_file_disagrees() {
    let mut bytes = package();
    let central = find(&bytes, b"PK\x01\x02");
    let near_end = (bytes.len() - 2) as u32;
    bytes[central + 42..central + 46].copy_from_slice(&near_end.to_le_bytes());
    assert!(!verdict(&bytes).unwrap());
}

#[test]
fn two_central_records_with_one_name_disagree() {
    let mut bytes = package();
    let central = second(&bytes, b"PK\x01\x02");
    bytes[central + 46..central + 51].copy_from_slice(b"a.xml");
    assert!(!verdict(&bytes).unwrap());
}

#[test]
fn two_entries_with_one_name_in_both_headers_disagree() {
    let mut bytes = package();
    let second_local = second(&bytes, b"PK\x03\x04");
    let second_central = second(&bytes, b"PK\x01\x02");
    bytes[second_central + 46..second_central + 46 + 5].copy_from_slice(b"a.xml");
    bytes[second_local + 30..second_local + 35].copy_from_slice(b"a.xml");
    assert!(!verdict(&bytes).unwrap());
}

#[test]
fn an_archive_with_bytes_before_it_agrees() {
    let mut bytes = b"a prefix before the archive".to_vec();
    bytes.extend(package());
    assert!(verdict(&bytes).unwrap());
}

#[test]
fn an_archive_comment_longer_than_a_central_record_agrees() {
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
    zip.set_comment("a comment that is longer than the forty-six bytes of a central record")
        .unwrap();
    zip.start_file("a.xml", options).unwrap();
    zip.write_all(b"<a/>").unwrap();
    assert!(verdict(&zip.finish().unwrap().into_inner()).unwrap());
}

fn package_with_entry_comments(names: [&str; 3]) -> Vec<u8> {
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .into_full_options()
        .with_file_comment("an entry comment that moves every later central record");
    let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
    for name in names {
        zip.start_file(name, options.clone()).unwrap();
        zip.write_all(b"<a/>").unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn central_records_with_entry_comments_are_walked_past_their_comments() {
    let bytes = package_with_entry_comments(["a.xml", "b.xml", "c.xml"]);
    assert!(verdict(&bytes).unwrap());
    let mut flipped = bytes;
    let after = second(&flipped, b"PK\x01\x02") + 4;
    let third = after + find(&flipped[after..], b"PK\x01\x02");
    flipped[third + 46..third + 51].copy_from_slice(b"b.xml");
    assert!(!verdict(&flipped).unwrap());
}
