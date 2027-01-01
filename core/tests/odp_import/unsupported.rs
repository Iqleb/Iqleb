use super::support::*;
use iqleb_core::rich_content::{ObjectContent, UnsupportedKind};

fn kind(deck: &iqleb_core::rich_content::Presentation, index: usize) -> UnsupportedKind {
    match &objects(deck, 0)[index].content {
        ObjectContent::Unsupported(unsupported) => unsupported.kind,
        other => panic!("{other:?}"),
    }
}

#[test]
fn charts_embedded_objects_and_media_become_typed_placeholders() {
    let slide = "<draw:frame svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"4cm\" svg:height=\"3cm\"><draw:object xlink:href=\"./Object 1\"/></draw:frame>\
<draw:frame svg:width=\"4cm\" svg:height=\"3cm\"><draw:object-ole xlink:href=\"./ObjectReplacement 2\"/></draw:frame>\
<draw:frame svg:width=\"4cm\" svg:height=\"3cm\"><draw:plugin xlink:href=\"movie.mp4\" draw:mime-type=\"video/mp4\"/></draw:frame>\
<draw:frame svg:width=\"4cm\" svg:height=\"3cm\"><draw:floating-frame xlink:href=\"http://example.org/\"/></draw:frame>";
    let mut odp = Odp::slides(&page("A", slide));
    odp.manifest = Some("<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"><manifest:file-entry manifest:full-path=\"Object 1/\" manifest:media-type=\"application/vnd.oasis.opendocument.chart\"/></manifest:manifest>".to_owned());
    let deck = odp
        .with_extra("Object 1/content.xml", "<x/>")
        .read()
        .unwrap();
    assert_eq!(kind(&deck, 0), UnsupportedKind::Chart);
    assert_eq!(kind(&deck, 1), UnsupportedKind::OleObject);
    assert_eq!(kind(&deck, 2), UnsupportedKind::Media);
    assert_eq!(kind(&deck, 3), UnsupportedKind::Other);
    let bounds = objects(&deck, 0)[0].frame.bounds.unwrap();
    assert_eq!(bounds.width_emu, 1_440_000);
    let slides: Vec<_> = deck
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.location.slide)
        .collect();
    assert!(slides.iter().all(|slide| *slide == Some(1)));
    assert!(constructs(&deck).contains(&"chart"));
}

#[test]
fn animations_and_transitions_are_flagged_per_slide() {
    let automatic = "<style:style style:name=\"dp1\" style:family=\"drawing-page\"><style:drawing-page-properties smil:type=\"fade\"/></style:style>";
    let slide = "<draw:page draw:name=\"A\" draw:style-name=\"dp1\" draw:master-page-name=\"Default\"><anim:par/></draw:page>";
    let deck = read_with(automatic, &(slide.to_owned() + &page("B", "")));
    assert!(deck.slides[0].has_animation && deck.slides[0].has_transition);
    assert!(!deck.slides[1].has_animation && !deck.slides[1].has_transition);
    assert!(constructs(&deck).contains(&"animation"));
    assert!(constructs(&deck).contains(&"transition"));
}
