use iqleb_core::audio::{open_m4a, PcmDecoder};

use super::support::*;

fn genre(items: Vec<Vec<u8>>) -> Option<String> {
    let alac = Alac {
        rate: 48_000,
        channels: 1,
        depth: 16,
        frame_length: 256,
    };
    let mut file = M4a::new(alac, &frames_of(1, 300, 16, full_scale));
    file.ilst = items;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.m4a");
    std::fs::write(&path, file.build()).unwrap();
    open_m4a(&path).unwrap().tags().genre.clone()
}

fn numbered(number: u16) -> Vec<u8> {
    item(b"gnre", 0, &number.to_be_bytes())
}

#[test]
fn a_numbered_genre_counts_from_one() {
    assert_eq!(genre(vec![numbered(18)]).as_deref(), Some("Rock"));
    assert_eq!(genre(vec![numbered(1)]).as_deref(), Some("Blues"));
}

#[test]
fn a_written_genre_wins_whatever_the_order() {
    let text = || text_item(b"\xA9gen", "Own words");
    assert_eq!(
        genre(vec![numbered(18), text()]).as_deref(),
        Some("Own words")
    );
    assert_eq!(
        genre(vec![text(), numbered(18)]).as_deref(),
        Some("Own words")
    );
}

#[test]
fn a_number_outside_the_table_names_nothing() {
    assert_eq!(genre(vec![numbered(0)]), None);
    assert_eq!(genre(vec![numbered(999)]), None);
}

#[test]
fn a_damaged_number_leaves_the_written_genre() {
    let items = vec![text_item(b"\xA9gen", "Own words"), item(b"gnre", 0, &[])];
    assert_eq!(genre(items).as_deref(), Some("Own words"));
}

#[test]
fn the_first_written_genre_wins() {
    let items = vec![text_item(b"\xA9gen", "A"), text_item(b"\xA9gen", "B")];
    assert_eq!(genre(items).as_deref(), Some("A"));
}
