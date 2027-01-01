use super::support::*;
use crate::common::utf16::utf16_hex;

const MANGA: &str = "<?xml version=\"1.0\"?>\n<ComicInfo>\n  <Title>Caf\u{e9} &amp; Cats</Title>\n  <Series>Neko</Series>\n  <Writer>A. Writer</Writer>\n  <Manga>YesAndRightToLeft</Manga>\n</ComicInfo>\n";

fn find(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

#[test]
fn comic_info_sets_title_series_writer_and_right_to_left_without_reordering_pages() {
    let dir = tempfile::tempdir().unwrap();
    let input = work(dir.path(), "manga.cbz");
    cbz(
        &input,
        &[
            ("ComicInfo.xml", MANGA.as_bytes()),
            ("2.png", &png(5, 6)),
            ("1.png", &png(4, 6)),
        ],
    );
    let output = work(dir.path(), "manga.pdf");
    let report = convert(&input, &output).unwrap();
    let pdf = Parsed::read(&output);
    assert_eq!(page_sizes(&pdf), [(4, 6), (5, 6)]);
    assert!(find(&pdf.bytes, "/ViewerPreferences << /Direction /R2L >>"));
    assert!(find(
        &pdf.bytes,
        &format!("/Title {}", utf16_hex("Caf\u{e9} & Cats"))
    ));
    assert!(find(
        &pdf.bytes,
        &format!("/Author {}", utf16_hex("A. Writer"))
    ));
    assert!(find(&pdf.bytes, &format!("/Subject {}", utf16_hex("Neko"))));
    assert!(report.note_details.is_empty());
}

#[test]
fn a_left_to_right_comic_has_no_direction_preference_and_the_series_titles_an_untitled_book() {
    let dir = tempfile::tempdir().unwrap();
    let input = work(dir.path(), "book.cbz");
    cbz(
        &input,
        &[
            (
                "comicinfo.XML",
                b"<ComicInfo><Series>Neko</Series><Manga>No</Manga></ComicInfo>",
            ),
            ("1.png", &png(4, 6)),
        ],
    );
    let output = work(dir.path(), "book.pdf");
    convert(&input, &output).unwrap();
    let pdf = Parsed::read(&output);
    assert!(!find(&pdf.bytes, "ViewerPreferences"));
    assert!(find(&pdf.bytes, &format!("/Title {}", utf16_hex("Neko"))));
    assert!(!find(&pdf.bytes, "/Author"));
}

#[test]
fn an_unreadable_comic_info_supplies_nothing_and_is_counted_as_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let input = work(dir.path(), "book.cbz");
    cbz(
        &input,
        &[
            ("ComicInfo.xml", b"<ComicInfo><Title>x</Series></ComicInfo>"),
            ("1.png", &png(4, 6)),
        ],
    );
    let output = work(dir.path(), "book.pdf");
    let report = convert(&input, &output).unwrap();
    let pdf = Parsed::read(&output);
    assert!(!find(&pdf.bytes, "/Title"));
    assert_eq!(report.note_details[0].count, Some(1));
}
