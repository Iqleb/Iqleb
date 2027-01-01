use iqleb_core::{NoteKind, OutputFormat};

use super::support::{convert_file, kmz, staged_bytes};

fn lost<const N: usize>(entries: [(&str, String); N]) -> Option<(u64, String)> {
    lost_from(&kmz(&entries))
}

fn lost_from(bytes: &[u8]) -> Option<(u64, String)> {
    let staged = staged_bytes("a.kmz", bytes);
    let (_, report) = convert_file(&staged.input, OutputFormat::Csv).unwrap();
    let count = report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::GeodataDropped)?
        .count
        .unwrap();
    let text = report
        .notes
        .iter()
        .find_map(|note| note.strip_prefix("not carried into the table: "));
    Some((count, text.unwrap().to_owned()))
}

fn links(hrefs: &[&str]) -> String {
    let links: String = hrefs
        .iter()
        .map(|href| format!("<NetworkLink><Link><href>{href}</href></Link></NetworkLink>"))
        .collect();
    format!("<kml><Document>{links}<Placemark/></Document></kml>")
}

fn note(count: u64, text: &str) -> Option<(u64, String)> {
    Some((count, text.to_owned()))
}

#[test]
fn kml_files_without_a_link_are_counted() {
    assert_eq!(
        lost([
            ("doc.kml", links(&[])),
            ("layers/hidden.kml", links(&[])),
            ("layers/OTHER.KML", links(&[])),
        ]),
        note(2, "2 unlinked KML files")
    );
    assert_eq!(
        lost([("a.kml", links(&[])), ("b.kml", links(&[]))]),
        note(1, "1 unlinked KML files")
    );
}

#[test]
fn files_reached_through_links_and_other_files_are_not_counted() {
    assert_eq!(
        lost([
            ("doc.kml", links(&["./layers/a.kml", "layers/a.kml"])),
            ("layers/a.kml", links(&["../b.kml"])),
            ("b.kml", links(&[])),
            ("files/picture.png", String::new()),
            ("nested.kmz", String::new()),
            ("__MACOSX/._doc.kml", String::new()),
        ]),
        None
    );
}

#[test]
fn a_file_that_only_an_unlinked_file_links_is_counted_too() {
    assert_eq!(
        lost([
            ("doc.kml", links(&[])),
            ("a.kml", links(&["b.kml"])),
            ("b.kml", links(&[])),
        ]),
        note(2, "2 unlinked KML files")
    );
}

#[test]
fn a_file_behind_a_skipped_link_is_counted_once_as_the_link() {
    for href in [
        "Layers/My Roads.KML",
        "layers/my%20roads.kml",
        "layers\\my roads.kml",
        "./x/../layers/my roads.kml?v=1",
        "layers/my roads.kml#top",
    ] {
        assert_eq!(
            lost([
                ("doc.kml", links(&[href])),
                ("layers/my roads.kml", links(&[])),
            ]),
            note(1, "1 network links"),
            "{href}"
        );
    }
}

#[test]
fn a_percent_sign_without_an_escape_stands_for_itself() {
    assert_eq!(
        lost([
            ("doc.kml", links(&["A 50% b%zz.kml"])),
            ("a 50% b%zz.kml", links(&[])),
        ]),
        note(1, "1 network links")
    );
}

#[test]
fn a_skipped_link_to_somewhere_else_does_not_hide_an_unlinked_file() {
    for href in [
        "http://example.com/a.kml",
        "missing.kml",
        "../a.kml",
        "/a.kml",
    ] {
        assert_eq!(
            lost([("doc.kml", links(&[href])), ("a.kml", links(&[]))]),
            note(2, "1 network links, 1 unlinked KML files"),
            "{href}"
        );
    }
}

#[test]
fn a_file_whose_name_differs_only_in_case_from_a_read_one_is_counted() {
    assert_eq!(
        lost([
            ("doc.kml", links(&["a.kml"])),
            ("a.kml", links(&[])),
            ("A.kml", links(&[])),
        ]),
        note(1, "1 unlinked KML files")
    );
}

#[test]
fn a_linked_name_without_the_utf8_flag_is_not_counted() {
    let mut bytes = kmz(&[("doc.kml", links(&["é.kml"])), ("é.kml", links(&[]))]);
    for (signature, flags) in [(b"PK\x03\x04", 7), (b"PK\x01\x02", 9)] {
        let starts: Vec<usize> = (0..bytes.len() - 4)
            .filter(|at| bytes[*at..].starts_with(signature))
            .collect();
        for start in starts {
            bytes[start + flags] &= !0x08;
        }
    }
    assert_eq!(lost_from(&bytes), None);
}
