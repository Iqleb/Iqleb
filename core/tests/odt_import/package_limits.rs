use super::support::*;
use iqleb_core::rich_content::DocumentBlock;

const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;

fn image_package(size: usize) -> Package {
    let mut bytes = PNG.to_vec();
    bytes.resize(size, 0);
    Package::body(
        "",
        "<text:p><draw:frame draw:name=\"f\" svg:width=\"2cm\" svg:height=\"1cm\" text:anchor-type=\"paragraph\"><draw:image xlink:href=\"Pictures/big.png\" xlink:type=\"simple\"/></draw:frame></text:p>",
    )
    .with_extra("Pictures/big.png", bytes)
}

fn image_count(package: &Package) -> usize {
    let document = package.read().expect("read");
    blocks(&document)
        .iter()
        .filter(|block| matches!(block, DocumentBlock::Image(_)))
        .count()
}

#[test]
fn an_image_of_exactly_the_size_limit_is_kept_and_one_byte_more_is_dropped() {
    assert_eq!(image_count(&image_package(MAX_IMAGE_BYTES)), 1);
    assert_eq!(image_count(&image_package(MAX_IMAGE_BYTES + 1)), 0);
}

fn declare_one_more_byte(bytes: &mut [u8], name: &str) {
    for (signature, name_at, size_at) in
        [(&b"PK\x03\x04"[..], 30, 22), (&b"PK\x01\x02"[..], 46, 24)]
    {
        let mut from = 0;
        while let Some(found) = bytes[from..]
            .windows(4)
            .position(|window| window == signature)
            .map(|offset| offset + from)
        {
            from = found + 4;
            if bytes[found + name_at..].starts_with(name.as_bytes()) {
                let size = u32::from_le_bytes(
                    bytes[found + size_at..found + size_at + 4]
                        .try_into()
                        .expect("four bytes"),
                );
                bytes[found + size_at..found + size_at + 4]
                    .copy_from_slice(&(size + 1).to_le_bytes());
            }
        }
    }
}

#[test]
fn a_part_that_expands_to_fewer_bytes_than_declared_is_refused() {
    let mut bytes = Package::body("", "<text:p>x</text:p>").bytes();
    declare_one_more_byte(&mut bytes, "content.xml");
    let directory = tempfile::TempDir::new().expect("tempdir");
    let path = directory.path().join("short.odt");
    std::fs::write(&path, bytes).expect("write");
    let error = iqleb_core::rich_content::read_odt(&path).expect_err("refused");
    assert!(
        error
            .to_string()
            .contains("disagree with the central-directory size"),
        "{error}"
    );
}
