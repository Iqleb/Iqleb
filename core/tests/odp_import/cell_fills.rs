use super::support::*;
use iqleb_core::rich_content::{read_odp, ObjectContent, Presentation, RgbColor};
use std::path::Path;

fn fills(deck: &Presentation) -> Vec<Vec<Option<RgbColor>>> {
    objects(deck, 0)
        .into_iter()
        .find(|object| matches!(object.content, ObjectContent::Table(_)))
        .and_then(|object| object.detail.table.as_ref())
        .expect("table detail")
        .cell_fills
        .clone()
}

fn rgb(red: u8, green: u8, blue: u8) -> Option<RgbColor> {
    Some(RgbColor { red, green, blue })
}

fn one_cell(properties: &str) -> Presentation {
    let style = format!(
        "<style:style style:name=\"ce1\" style:family=\"table-cell\">{properties}</style:style>"
    );
    let table = "<draw:frame svg:width=\"6cm\" svg:height=\"2cm\"><table:table><table:table-column/><table:table-row><table:table-cell table:style-name=\"ce1\"><text:p>A</text:p></table:table-cell></table:table-row></table:table></draw:frame>";
    read_with(&style, &page("A", table))
}

#[test]
fn a_table_saved_by_libreoffice_keeps_its_cell_colours() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/odp/libreoffice-table.odp");
    let deck = read_odp(&path).expect("deck").presentation;
    let (header, odd, even) = (
        rgb(0x4f, 0x81, 0xbd),
        rgb(0xd0, 0xd8, 0xe7),
        rgb(0xe9, 0xec, 0xf3),
    );
    assert_eq!(fills(&deck), [[header; 3], [odd; 3], [even; 3], [odd; 3]]);
}

#[test]
fn a_cell_fill_that_is_no_plain_colour_is_reported() {
    for (kind, expected) in [
        ("gradient", vec!["table cell fill"]),
        ("bitmap", vec!["table cell fill"]),
        ("none", vec![]),
    ] {
        let deck = one_cell(&format!(
            "<loext:graphic-properties xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" draw:fill=\"{kind}\" draw:fill-color=\"#ffcc00\"/>"
        ));
        assert_eq!(fills(&deck), [[None]], "{kind}");
        assert_eq!(constructs(&deck), expected);
    }
}

#[test]
fn graphic_properties_without_a_fill_keep_the_background_of_the_cell() {
    let deck = one_cell("<style:table-cell-properties fo:background-color=\"#ff0000\"/><loext:graphic-properties xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" fo:padding-top=\"1cm\"/>");
    assert_eq!(fills(&deck), [[rgb(255, 0, 0)]]);
}
