use super::support::*;
use iqleb_core::rich_content::DocumentBlock;

fn frame(href: &str, extra: &str) -> String {
    format!(
        "<draw:frame draw:name=\"f\" svg:width=\"2cm\" svg:height=\"1cm\" text:anchor-type=\"paragraph\"><draw:image xlink:href=\"{href}\" xlink:type=\"simple\"/>{extra}</draw:frame>"
    )
}

fn images(document: &iqleb_core::rich_content::Document) -> Vec<&iqleb_core::rich_content::Image> {
    blocks(document)
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Image(image) => Some(image),
            _ => None,
        })
        .collect()
}

#[test]
fn an_embedded_png_becomes_an_image_block_with_size_and_alt_text() {
    let package = Package::body(
        "",
        &format!(
            "<text:p>before {}after</text:p>",
            frame(
                "Pictures/one.png",
                "<svg:title>Alt</svg:title><svg:desc>Longer description</svg:desc>"
            )
        ),
    )
    .with_extra("Pictures/one.png", PNG);
    let document = package.read().expect("read");
    let image = images(&document)[0];
    assert_eq!(image.alt_text.as_deref(), Some("Alt"));
    assert_eq!(image.description.as_deref(), Some("Longer description"));
    let size = image.size.expect("size");
    assert_eq!((size.width_emu, size.height_emu), (720_000, 360_000));
    assert_eq!(document.media[&image.media].media_type, "image/png");
    assert_eq!(document.media[&image.media].bytes, PNG);
    assert_eq!(paragraph_texts(&document), ["before", "after"]);
    assert!(matches!(blocks(&document)[1], DocumentBlock::Image(_)));
}

#[test]
fn an_image_used_twice_is_stored_once() {
    let package = Package::body(
        "",
        &format!(
            "<text:p>{}</text:p><text:p>{}</text:p>",
            frame("./Pictures/one.png", ""),
            frame("Pictures/one.png", "")
        ),
    )
    .with_extra("Pictures/one.png", PNG);
    let document = package.read().expect("read");
    assert_eq!(images(&document).len(), 2);
    assert_eq!(document.media.len(), 1);
}

#[test]
fn inline_binary_data_is_decoded() {
    let encoded = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVQIHWP4z8DwHwAFAAH/ye+S7wAAAABJRU5ErkJggg==";
    let document = read_body(&format!(
        "<text:p><draw:frame svg:width=\"1cm\" svg:height=\"1cm\"><draw:image><office:binary-data>{encoded}</office:binary-data></draw:image></draw:frame></text:p>"
    ));
    assert_eq!(images(&document).len(), 1);
}

#[test]
fn unsupported_remote_and_missing_images_are_dropped_and_reported() {
    let package = Package::body(
        "",
        &format!(
            "<text:p>{}</text:p><text:p>{}</text:p><text:p>{}</text:p>",
            frame("Pictures/anim.gif", ""),
            frame("https://example.com/x.png", ""),
            frame("Pictures/absent.png", "")
        ),
    )
    .with_extra("Pictures/anim.gif", GIF);
    let document = package.read().expect("read");
    assert!(images(&document).is_empty());
    let mut constructs = diagnostic_constructs(&document);
    constructs.sort_unstable();
    assert_eq!(
        constructs,
        ["image format", "missing image", "remote image"]
    );
}

#[test]
fn a_path_that_leaves_the_package_is_not_read() {
    let package = Package::body(
        "",
        &format!("<text:p>{}</text:p>", frame("../outside.png", "")),
    );
    let document = package.read().expect("read");
    assert!(images(&document).is_empty());
    assert_eq!(diagnostic_constructs(&document), ["remote image"]);
}

#[test]
fn an_image_inside_a_table_cell_is_dropped_and_reported() {
    let package = Package::body(
        "",
        &format!(
            "<table:table><table:table-row><table:table-cell><text:p>t{}</text:p></table:table-cell></table:table-row></table:table>",
            frame("Pictures/one.png", "")
        ),
    )
    .with_extra("Pictures/one.png", PNG);
    let document = package.read().expect("read");
    assert_eq!(cell_texts(tables(&document)[0]), [vec!["t"]]);
    assert_eq!(diagnostic_constructs(&document), ["image in table cell"]);
}
