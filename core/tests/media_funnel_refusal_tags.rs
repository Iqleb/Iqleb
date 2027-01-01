use crate::common::error_fields::{assert_tag, refuse};
use crate::common::packages::zip_with;
use iqleb_core::OutputFormat;

#[test]
fn a_damaged_zip_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let error = refuse(dir.path(), "a.zip", &[b'x'; 64], OutputFormat::Tar);
    assert_tag(&error, "read-refused", "not a valid ZIP archive");
}

#[test]
fn an_audio_file_with_a_wrong_header_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let error = refuse(dir.path(), "a.wav", &[b'x'; 64], OutputFormat::Flac);
    assert_tag(&error, "media-refused", "RIFF");
}

#[test]
fn a_video_file_with_a_damaged_structure_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = vec![0, 0, 0, 16];
    bytes.extend_from_slice(b"ftypisom\0\0\0\0");
    bytes.extend_from_slice(&[0xff, 0xff, 0xff, 0xff]);
    bytes.extend_from_slice(b"moov");
    let error = refuse(dir.path(), "a.mp4", &bytes, OutputFormat::Mkv);
    assert_eq!(
        error
            .fields()
            .into_iter()
            .find(|(key, _)| *key == "detailTag")
            .map(|(_, value)| value)
            .as_deref(),
        Some("media-refused"),
        "{error}"
    );
}

#[test]
fn a_comic_archive_without_pages_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let error = refuse(
        dir.path(),
        "pages.cbz",
        &zip_with(&[("notes.txt", b"x")]),
        OutputFormat::Pdf,
    );
    assert_tag(&error, "media-refused", "it holds no page images");
}

#[test]
fn a_damaged_font_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let error = refuse(dir.path(), "a.ttf", &[b'x'; 64], OutputFormat::Woff2);
    assert_tag(&error, "read-refused", "the font is damaged");
}

#[test]
fn a_caption_file_whose_xml_is_refused_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let error = refuse(
        dir.path(),
        "a.ttml",
        b"<!DOCTYPE tt [<!ENTITY x \"y\">]><tt/>",
        OutputFormat::Srt,
    );
    assert_tag(&error, "read-refused", "the XML is not usable");
}
