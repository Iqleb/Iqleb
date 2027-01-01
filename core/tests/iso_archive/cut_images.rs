use iqleb_core::OutputFormat;

use crate::common::edge_cases::{refused, run};

const DESCRIPTOR_END: usize = 17 * 2048;

#[test]
fn an_image_cut_before_its_volume_descriptor_ends_is_refused() {
    let whole = include_bytes!("../fixtures/iso/plain.iso");
    for length in [
        512,
        2048,
        16 * 2048,
        16 * 2048 + 1,
        16 * 2048 + 5,
        16 * 2048 + 6,
        DESCRIPTOR_END - 1,
    ] {
        refused("case.iso", &whole[..length], OutputFormat::Zip);
    }
}

#[test]
fn a_zero_filled_file_is_an_empty_archive_only_as_a_tar() {
    for name in ["case.zip", "case.tar.gz"] {
        refused(name, &[0; 2048], OutputFormat::Tar);
    }
    let empty = run("case.tar", &[0; 2048], OutputFormat::Zip);
    empty.converted.unwrap();
    let zip = zip::ZipArchive::new(std::io::Cursor::new(empty.output)).unwrap();
    assert!(zip.is_empty());
}
