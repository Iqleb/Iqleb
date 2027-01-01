use super::support::*;
use iqleb_core::rich_content::HeadingLevel;

fn sample() -> Package {
    build(&document_of(vec![
        heading(HeadingLevel::Level1, "One"),
        paragraph("alpha"),
        heading(HeadingLevel::Level2, "One point one"),
        paragraph("beta"),
        heading(HeadingLevel::Level1, "Two"),
        paragraph("gamma"),
    ]))
}

#[test]
fn the_mimetype_entry_comes_first_stored_without_an_extra_field() {
    let package = sample();
    assert_eq!(package.names[0], "mimetype");
    let bytes = &package.bytes;
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    assert_eq!(u16::from_le_bytes([bytes[8], bytes[9]]), 0, "stored");
    assert_eq!(u16::from_le_bytes([bytes[28], bytes[29]]), 0, "extra field");
    let name_length = usize::from(u16::from_le_bytes([bytes[26], bytes[27]]));
    assert_eq!(&bytes[30..30 + name_length], b"mimetype");
    assert_eq!(
        &bytes[30 + name_length..30 + name_length + 20],
        b"application/epub+zip"
    );
}

#[test]
fn every_xml_part_is_well_formed_and_the_container_points_at_the_package() {
    let mut package = sample();
    let container = package.text("META-INF/container.xml");
    assert!(container.contains("full-path=\"OEBPS/content.opf\""));
    for name in package.names.clone() {
        if name.ends_with(".xhtml") || name.ends_with(".opf") || name.ends_with(".xml") {
            let xml = package.text(&name);
            assert_well_formed_xml(&name, &xml);
        }
    }
}

#[test]
fn the_manifest_lists_every_part_and_the_spine_lists_every_chapter() {
    let mut package = sample();
    let opf = package.text("OEBPS/content.opf");
    for href in attribute_values(&opf, "href") {
        assert!(
            package.names.contains(&format!("OEBPS/{href}")),
            "manifest names a missing part {href}"
        );
    }
    let ids = attribute_values(&opf, "id");
    for idref in attribute_values(&opf, "idref") {
        assert!(ids.contains(&idref), "spine names unknown item {idref}");
    }
    assert_eq!(
        attribute_values(&opf, "idref").len(),
        package.chapters().len()
    );
    assert!(opf.contains("properties=\"nav\""));
    assert!(opf.contains("version=\"3.0\""));
}

#[test]
fn metadata_has_title_language_identifier_and_a_fixed_timestamp() {
    let mut document = document_of(vec![
        heading(HeadingLevel::Level1, "Heading title"),
        paragraph("x"),
    ]);
    document.metadata.language = Some("fr".to_owned());
    document.metadata.authors = vec!["A. Writer".to_owned()];
    document.metadata.keywords = vec!["one".to_owned(), "two".to_owned()];
    document.metadata.description = Some("About & more".to_owned());
    let mut package = build(&document);
    let opf = package.text("OEBPS/content.opf");
    assert!(opf.contains("<dc:title>Heading title</dc:title>"), "{opf}");
    assert!(opf.contains("<dc:language>fr</dc:language>"));
    assert!(opf.contains("<dc:creator>A. Writer</dc:creator>"));
    assert!(opf.contains("<dc:subject>one</dc:subject>"));
    assert!(opf.contains("<dc:description>About &amp; more</dc:description>"));
    assert!(opf.contains("<meta property=\"dcterms:modified\">2000-01-01T00:00:00Z</meta>"));
    let identifier = opf
        .split("<dc:identifier id=\"book-id\">")
        .nth(1)
        .and_then(|rest| rest.split('<').next())
        .unwrap();
    assert!(identifier.starts_with("urn:uuid:"), "{identifier}");
    assert_eq!(identifier.len(), "urn:uuid:".len() + 36);
}

#[test]
fn language_defaults_to_undetermined_and_the_title_to_the_file_name() {
    let mut package = build(&document_of(vec![paragraph("plain")]));
    let opf = package.text("OEBPS/content.opf");
    assert!(opf.contains("<dc:language>und</dc:language>"), "{opf}");
    assert!(opf.contains("<dc:title>fallback</dc:title>"), "{opf}");
}

#[test]
fn the_identifier_follows_the_content_not_the_run() {
    let a = build_bytes(&document_of(vec![paragraph("same")]));
    let b = build_bytes(&document_of(vec![paragraph("same")]));
    let c = build_bytes(&document_of(vec![paragraph("different")]));
    assert_eq!(a, b, "repeated runs give identical bytes");
    let identifier = |bytes: Vec<u8>| {
        let mut package = Package::open(bytes);
        let opf = package.text("OEBPS/content.opf");
        opf.split("<dc:identifier id=\"book-id\">")
            .nth(1)
            .and_then(|rest| rest.split('<').next())
            .unwrap()
            .to_owned()
    };
    assert_ne!(identifier(a), identifier(c));
}

#[test]
fn entries_carry_the_fixed_zip_timestamp() {
    let package = sample();
    let bytes = &package.bytes;
    assert_eq!(&bytes[10..14], &[0, 0, 33, 0], "1980-01-01 00:00:00");
}

#[test]
fn right_to_left_documents_set_direction_everywhere() {
    let mut document = document_of(vec![
        right_to_left("مرحبا بالعالم"),
        right_to_left("שלום עולם"),
        paragraph("latin"),
    ]);
    document.metadata.language = Some("ar".to_owned());
    let mut package = build(&document);
    let opf = package.text("OEBPS/content.opf");
    assert!(
        opf.contains("<spine toc=\"ncx\" page-progression-direction=\"rtl\">"),
        "{opf}"
    );
    assert!(opf.contains("dir=\"rtl\""));
    let chapter = package.text("OEBPS/chapter-0001.xhtml");
    assert!(chapter.contains(
        "<html xmlns=\"http://www.w3.org/1999/xhtml\" lang=\"ar\" xml:lang=\"ar\" dir=\"rtl\">"
    ));
    assert!(chapter.contains("dir=\"rtl\">مرحبا بالعالم</p>"));
    assert!(chapter.contains("dir=\"rtl\">שלום עולם</p>"));
    assert!(package.text("OEBPS/nav.xhtml").contains("dir=\"rtl\""));
}

#[test]
fn left_to_right_documents_keep_the_default_progression() {
    let mut package = sample();
    let opf = package.text("OEBPS/content.opf");
    assert!(opf.contains("<spine toc=\"ncx\">"), "{opf}");
    assert!(!opf.contains("page-progression-direction"));
}
