use iqleb_core::{convert, frame_count, inspect, ConvertOptions, OutputFormat, SheetSelector};
use std::path::PathBuf;

const TARGETS: [OutputFormat; 7] = [
    OutputFormat::Png,
    OutputFormat::Jpeg,
    OutputFormat::Bmp,
    OutputFormat::Tiff,
    OutputFormat::Webp,
    OutputFormat::Gif,
    OutputFormat::Pdf,
];

fn gif(screen_flags: u8, blocks: &[u8]) -> Vec<u8> {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend_from_slice(&[2, 0, 2, 0, screen_flags, 0, 0]);
    if screen_flags & 0x80 != 0 {
        bytes.extend_from_slice(&[0; 6]);
    }
    bytes.extend_from_slice(blocks);
    bytes
}

fn fixtures() -> Vec<(&'static str, Vec<u8>)> {
    let comment = b"\x21\xfe\x02hi\x00;".as_slice();
    let graphic_control = b"\x21\xf9\x04\x00\x00\x00\x00\x00;".as_slice();
    let application = b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00;".as_slice();
    vec![
        ("trailer only", gif(0x80, b";")),
        ("comment", gif(0x80, comment)),
        ("graphic control", gif(0x80, graphic_control)),
        ("application", gif(0x80, application)),
        ("no colour table, trailer only", gif(0, b";")),
        ("no colour table, comment", gif(0, comment)),
    ]
}

fn sentence(path: &std::path::Path) -> String {
    format!(
        "'{}' isn't valid — expected GIF: the file holds no image",
        path.display()
    )
}

fn assert_refused(path: &std::path::Path, error: &iqleb_core::IqlebError, what: &str) {
    assert_eq!(error.to_string(), sentence(path), "{what}");
    assert_eq!(error.kind(), "invalid-data", "{what}");
    let fields = error.fields();
    assert!(
        fields.contains(&("detailTag", "image-damaged".to_string())),
        "{what}: {error:?}"
    );
    assert!(
        fields.contains(&("innerMessage", "the file holds no image".to_string())),
        "{what}: {error:?}"
    );
}

fn write(dir: &std::path::Path, bytes: &[u8]) -> PathBuf {
    let path = dir.join("zf.gif");
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn a_gif_with_no_image_block_is_refused_in_one_sentence_by_inspect_and_the_frame_count() {
    let dir = tempfile::tempdir().unwrap();
    for (what, bytes) in fixtures() {
        let path = write(dir.path(), &bytes);
        assert_refused(&path, &inspect(&path, None).unwrap_err(), what);
        assert_refused(&path, &frame_count(&path).unwrap_err(), what);
    }
}

#[test]
fn a_gif_with_no_image_block_is_refused_in_one_sentence_by_every_target() {
    let dir = tempfile::tempdir().unwrap();
    for (what, bytes) in fixtures() {
        let path = write(dir.path(), &bytes);
        for to in TARGETS {
            for sheet in [None, Some(SheetSelector::Index(0))] {
                let output = dir.path().join("out");
                let options = ConvertOptions {
                    to,
                    sheet: sheet.clone(),
                    ..Default::default()
                };
                let error = convert(&path, &output, &options, |_| {}).unwrap_err();
                assert_refused(&path, &error, &format!("{what} to {to:?} {sheet:?}"));
                assert!(!output.exists(), "{what} to {to:?}");
            }
        }
    }
}

#[test]
fn a_gif_cut_before_its_trailer_keeps_the_truncation_sentence() {
    let dir = tempfile::tempdir().unwrap();
    for bytes in [gif(0x80, b""), gif(0x80, b"\x21\xfe\x02hi\x00")] {
        let path = write(dir.path(), &bytes);
        let error = inspect(&path, None).unwrap_err();
        assert!(
            error
                .to_string()
                .ends_with("the file is truncated or empty"),
            "{error}"
        );
    }
}

#[test]
fn a_gif_with_an_image_block_still_reads_and_a_file_named_with_the_sentence_is_not_confused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("the file holds no image.gif");
    {
        let mut encoder =
            image::codecs::gif::GifEncoder::new(std::fs::File::create(&path).unwrap());
        encoder
            .encode_frame(image::Frame::new(image::RgbaImage::new(2, 2)))
            .unwrap();
    }
    assert_eq!(frame_count(&path).unwrap(), 1);
    inspect(&path, None).unwrap();
}

#[test]
fn a_valid_gif_with_trailing_bytes_and_a_directory_named_like_one_keep_their_old_results() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trailing.gif");
    {
        let mut encoder =
            image::codecs::gif::GifEncoder::new(std::fs::File::create(&path).unwrap());
        encoder
            .encode_frame(image::Frame::new(image::RgbaImage::new(2, 2)))
            .unwrap();
    }
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.extend_from_slice(b"\0\0trailing bytes;\x3b");
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(frame_count(&path).unwrap(), 1);
    inspect(&path, None).unwrap();

    let folder = dir.path().join("folder.gif");
    std::fs::create_dir(&folder).unwrap();
    let error = inspect(&folder, None).unwrap_err();
    assert!(!error.to_string().contains("holds no image"), "{error}");
}
