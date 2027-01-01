use iqleb_core::rich_content::Presentation;
use iqleb_core::{convert, OutputFormat};

use super::support::*;
use crate::common::options::options_for;

const BOX: &str = "svg:width=\"4cm\" svg:height=\"3cm\"";
const NOTE: &str = "<office:annotation><dc:creator>Ada</dc:creator><text:p>Check this</text:p></office:annotation>";

fn skewed(transform: &str) -> String {
    format!("<draw:custom-shape {BOX} draw:transform=\"{transform}\"><draw:enhanced-geometry draw:type=\"rectangle\"/></draw:custom-shape>")
}

fn losses(deck: &Presentation) -> Vec<(String, Vec<usize>)> {
    scene_of(deck).report.downgrades.into_iter().collect()
}

#[test]
fn a_cell_fill_a_skew_and_a_comment_are_each_named_once() {
    let style = "<style:style style:name=\"ce1\" style:family=\"table-cell\"><loext:graphic-properties xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" draw:fill=\"gradient\"/></style:style>";
    let cell = "<table:table-cell table:style-name=\"ce1\"><text:p>A</text:p></table:table-cell>";
    let table = format!("<draw:frame {BOX}><table:table><table:table-column/><table:table-column/><table:table-row>{cell}{cell}</table:table-row></table:table></draw:frame>");
    let skew = skewed("skewX (0.5) translate (1cm 1cm)");
    let odp = Odp::new(
        style,
        &(page("A", "") + &page("B", &format!("{table}{skew}{skew}{NOTE}{NOTE}"))),
    );
    let expected = ["comments", "shape skew", "table cell fill"]
        .map(|construct| (construct.to_owned(), vec![2]));
    assert_eq!(losses(&odp.read().unwrap()), expected);

    let directory = tempfile::tempdir().unwrap();
    let input = odp.write(directory.path());
    for (to, slides) in [(OutputFormat::Pdf, "slide 2"), (OutputFormat::Pptx, "")] {
        let output = directory.path().join(format!("out.{}", to.extension()));
        let report = convert(&input, &output, &options_for(to), |_| {}).unwrap();
        for construct in ["comments", "shape skew", "table cell fill"] {
            assert!(
                report
                    .notes
                    .iter()
                    .any(|note| note.contains(construct) && note.contains(slides)),
                "{to:?} {construct}: {:?}",
                report.notes
            );
        }
    }
}

#[test]
fn a_comment_in_the_namespace_that_libreoffice_writes_is_named() {
    let note = NOTE
        .replace("office:annotation", "officeooo:annotation")
        .replacen(
            "<officeooo:annotation",
            "<officeooo:annotation xmlns:officeooo=\"http://openoffice.org/2009/office\"",
            1,
        );
    assert_eq!(
        losses(&read_pages(&page("A", &note))),
        [("comments".to_owned(), vec![1])]
    );
}

#[test]
fn an_unknown_transform_is_named_without_the_text_of_the_file() {
    let deck = read_pages(&page("A", &skewed("wobble (3)")));
    assert!(constructs(&deck)
        .iter()
        .any(|construct| construct.contains("wobble")));
    assert_eq!(losses(&deck), [("shape transform".to_owned(), vec![1])]);
}

#[test]
fn a_plain_slide_reports_no_loss() {
    assert!(losses(&read_pages(&page("A", &skewed("translate (1cm 1cm)")))).is_empty());
}
