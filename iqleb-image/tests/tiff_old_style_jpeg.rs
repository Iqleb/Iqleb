#[path = "support/tiff_fixtures.rs"]
#[allow(dead_code)]
mod tiff_fixtures;

use iqleb_image::{decode_from_memory, decode_from_path};
use tiff_fixtures::{build, Page};

fn page(tags: &[(u16, &[u16])]) -> Vec<u8> {
    build(&[Page::new(4, 2, vec![0; 24], tags)]).0
}

fn variants() -> Vec<Vec<u8>> {
    vec![
        page(&[(258, &[8, 8, 8]), (259, &[6]), (262, &[6]), (277, &[3])]),
        page(&[(258, &[8, 8, 8]), (259, &[6]), (262, &[2]), (277, &[3])]),
        page(&[(258, &[8]), (259, &[6]), (262, &[1]), (277, &[1])]),
    ]
}

#[test]
fn old_style_jpeg_is_named_not_blamed_on_the_colour_type() {
    let dir = tempfile::tempdir().unwrap();
    for bytes in variants() {
        let path = dir.path().join("ojpeg.tif");
        std::fs::write(&path, &bytes).unwrap();
        for text in [
            decode_from_path(&path).unwrap_err().to_string(),
            decode_from_memory(&bytes).unwrap_err().to_string(),
        ] {
            assert!(
                text.contains("TIFF variant Iqleb can't read (old-style JPEG (compression 6))"),
                "{text}"
            );
        }
    }
}
