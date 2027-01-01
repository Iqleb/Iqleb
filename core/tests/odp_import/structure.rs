use super::support::*;
use iqleb_core::rich_content::read_odp;

#[test]
fn pages_become_slides_in_order_with_page_size() {
    let deck = read_pages(&(page("One", "") + &page("Two", "") + &page("Three", "")));
    assert_eq!(deck.slides.len(), 3);
    assert_eq!(deck.slides[1].name.as_deref(), Some("Two"));
    let size = deck.slide_size.expect("slide size");
    assert_eq!((size.width_emu, size.height_emu), (10_080_000, 5_670_000));
    assert_eq!(deck.slides[0].canvas, Some(size));
    deck.validate().expect("valid model");
}

#[test]
fn portrait_page_size_is_kept() {
    let layout = "<style:page-layout style:name=\"PM1\"><style:page-layout-properties fo:page-width=\"15.75cm\" fo:page-height=\"28cm\" style:print-orientation=\"portrait\"/></style:page-layout>";
    let styles = Odp::slides("").styles.unwrap().replace(LAYOUT, layout);
    let deck = Odp::slides(&page("P", ""))
        .with_styles(styles)
        .read()
        .unwrap();
    let size = deck.slide_size.unwrap();
    assert!(size.height_emu > size.width_emu);
}

#[test]
fn master_page_decorations_are_drawn_and_placeholders_are_not() {
    let master = "<style:master-page style:name=\"Default\" style:page-layout-name=\"PM1\"><draw:custom-shape svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"2cm\" svg:height=\"1cm\"><draw:enhanced-geometry draw:type=\"rectangle\"/></draw:custom-shape><draw:frame presentation:class=\"title\" svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"5cm\" svg:height=\"2cm\"><draw:text-box><text:p>Click to edit</text:p></draw:text-box></draw:frame></style:master-page>";
    let styles = super::support::styles("", "", master);
    let deck = Odp::slides(&page("A", ""))
        .with_styles(styles)
        .read()
        .unwrap();
    assert_eq!(objects(&deck, 0).len(), 1);
    assert_eq!(deck.masters.len(), 1);
    assert_eq!(deck.masters[0].name.as_deref(), Some("Default"));
    assert_eq!(deck.slides[0].layout.map(|layout| layout.master), Some(0));
}

#[test]
fn placeholder_without_frame_inherits_the_master_frame() {
    let master = "<style:master-page style:name=\"Default\" style:page-layout-name=\"PM1\"><draw:frame presentation:class=\"title\" svg:x=\"1cm\" svg:y=\"2cm\" svg:width=\"5cm\" svg:height=\"3cm\"><draw:text-box/></draw:frame></style:master-page>";
    let styles = super::support::styles("", "", master);
    let slide = page(
        "A",
        "<draw:frame presentation:class=\"title\"><draw:text-box><text:p>Hello</text:p></draw:text-box></draw:frame>",
    );
    let deck = Odp::slides(&slide).with_styles(styles).read().unwrap();
    let bounds = objects(&deck, 0)[0].frame.bounds.expect("inherited bounds");
    assert_eq!((bounds.x_emu, bounds.width_emu), (360_000, 1_800_000));
}

#[test]
fn hidden_flag_notes_and_background_come_from_the_page() {
    let automatic = "<style:style style:name=\"dp1\" style:family=\"drawing-page\"><style:drawing-page-properties presentation:visibility=\"hidden\" draw:fill=\"solid\" draw:fill-color=\"#336699\"/></style:style>";
    let slide = "<draw:page draw:name=\"H\" draw:style-name=\"dp1\" draw:master-page-name=\"Default\"><presentation:notes><draw:frame presentation:class=\"notes\"><draw:text-box><text:p>Say hello</text:p></draw:text-box></draw:frame></presentation:notes></draw:page>";
    let deck = read_with(automatic, slide);
    assert!(deck.slides[0].hidden);
    assert_eq!(deck.slides[0].notes.len(), 1);
    assert_eq!(text_of(&deck.slides[0].notes[0]), "Say hello");
    assert!(matches!(
        deck.slides[0].background,
        Some(iqleb_core::rich_content::ShapeFill::Solid(color)) if (color.red, color.green, color.blue) == (0x33, 0x66, 0x99)
    ));
}

#[test]
fn metadata_is_read_from_meta_xml() {
    let mut odp = Odp::slides(&page("A", ""));
    odp.meta = Some(format!("<office:document-meta {NAMESPACES}><office:meta><dc:title>Quarterly</dc:title><dc:creator>Sam</dc:creator><meta:keyword>a</meta:keyword></office:meta></office:document-meta>"));
    let deck = odp.read().unwrap();
    assert_eq!(deck.metadata.title.as_deref(), Some("Quarterly"));
    assert_eq!(deck.metadata.authors, ["Sam"]);
    assert_eq!(deck.metadata.keywords, ["a"]);
}

#[test]
fn the_initial_creator_is_the_author() {
    let mut odp = Odp::slides(&page("A", ""));
    odp.meta = Some(format!("<office:document-meta {NAMESPACES}><office:meta><dc:creator>Last Editor</dc:creator><meta:initial-creator>First Author</meta:initial-creator></office:meta></office:document-meta>"));
    assert_eq!(odp.read().unwrap().metadata.authors, ["First Author"]);
}

#[test]
fn flat_fodp_reads_like_the_package() {
    let flat = format!(
        "<?xml version=\"1.0\"?><office:document {NAMESPACES} office:mimetype=\"{MIMETYPE}\"><office:automatic-styles>{LAYOUT}</office:automatic-styles><office:master-styles>{MASTER}</office:master-styles><office:body><office:presentation>{}</office:presentation></office:body></office:document>",
        page("Flat", &text_box("1cm", "1cm", "5cm", "2cm", "<text:p>Flat text</text:p>"))
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deck.fodp");
    std::fs::write(&path, flat).unwrap();
    let deck = read_odp(&path).expect("flat deck").presentation;
    assert_eq!(deck.slides.len(), 1);
    assert_eq!(text_of(shape_text(objects(&deck, 0)[0])[0]), "Flat text");
}

#[test]
fn a_utf16_flat_fodp_is_refused_by_name() {
    let text = format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-16\"?><office:document {NAMESPACES} office:mimetype=\"{MIMETYPE}\"/>"
    );
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in [
        (
            "le.fodp",
            text.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        ),
        (
            "be.fodp",
            text.encode_utf16()
                .flat_map(u16::to_be_bytes)
                .collect::<Vec<u8>>(),
        ),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        let error = read_odp(&path).unwrap_err();
        assert_eq!(error.kind(), "unsupported-feature", "{name}: {error}");
        assert!(
            error
                .to_string()
                .contains("the XML is UTF-16; only UTF-8 is read"),
            "{name}: {error}"
        );
    }
}

#[test]
fn a_page_naming_an_unknown_master_uses_the_first_master() {
    let slide = "<draw:page draw:name=\"A\" draw:master-page-name=\"Missing\"/>";
    let deck = read_pages(slide);
    assert_eq!(deck.slides[0].layout.map(|layout| layout.master), Some(0));
}
