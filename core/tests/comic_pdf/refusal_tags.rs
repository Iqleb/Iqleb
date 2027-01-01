use crate::common::error_fields::tag;
use iqleb_core::{ConvertOptions, OutputFormat, SheetSelector};

use super::support::*;

#[test]
fn a_page_option_on_a_comic_archive_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("book.cbz");
    cbz(&input, &[("1.png", &png(2, 2))]);
    let options = ConvertOptions {
        to: OutputFormat::Pdf,
        sheet: Some(SheetSelector::Index(1)),
        ..Default::default()
    };
    let error =
        iqleb_core::convert(&input, &dir.path().join("book.pdf"), &options, |_| {}).unwrap_err();
    assert_eq!(tag(&error).as_deref(), Some("media-refused"), "{error}");
}

#[test]
fn a_comic_archive_of_another_archive_kind_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("book.cbz");
    std::fs::write(&input, b"MSCF\0\0\0\0").unwrap();
    let error = convert(&input, &dir.path().join("book.pdf")).unwrap_err();
    assert_eq!(tag(&error).as_deref(), Some("media-refused"), "{error}");
}
