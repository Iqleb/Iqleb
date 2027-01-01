use std::fs;
use std::path::PathBuf;

use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::io::Write;
use tempfile::TempDir;

use super::support::{convert_to_epub, text_page, write_pdf_with};

fn pdf_with_xmp_stream(
    directory: &TempDir,
    stream_entries: &str,
    packet: &[u8],
    info_title: Option<&str>,
) -> PathBuf {
    let path = write_pdf_with(
        directory,
        "xmp-book.pdf",
        &[text_page(&["Body"])],
        "/Metadata 20 0 R",
        info_title,
    );
    let bytes = fs::read(&path).unwrap();
    let marker = b"trailer";
    let at = bytes
        .windows(marker.len())
        .position(|window| window == marker)
        .unwrap();
    let mut patched = bytes[..at].to_vec();
    patched.extend_from_slice(
        format!(
            "20 0 obj\n<< /Type /Metadata /Subtype /XML {stream_entries}/Length {} >>\nstream\n",
            packet.len()
        )
        .as_bytes(),
    );
    patched.extend_from_slice(packet);
    patched.extend_from_slice(b"\nendstream\nendobj\n");
    patched.extend_from_slice(&bytes[at..]);
    fs::write(&path, patched).unwrap();
    path
}

fn packet(title_markup: &str) -> Vec<u8> {
    format!(
        "<?xpacket begin=\"\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\">{title_markup}</rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
    )
    .into_bytes()
}

fn alt_title(title: &str) -> String {
    format!(
        "<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">{title}</rdf:li></rdf:Alt></dc:title>"
    )
}

fn assert_opf_title(stream_entries: &str, packet: &[u8], info_title: Option<&str>, title: &str) {
    let directory = tempfile::tempdir().unwrap();
    let source = pdf_with_xmp_stream(&directory, stream_entries, packet, info_title);
    let (_, mut package, _) = convert_to_epub(&source, &directory).unwrap();
    let opf = package.text("OEBPS/content.opf");
    assert!(
        opf.contains(&format!("<dc:title>{title}</dc:title>")),
        "{opf}"
    );
}

fn assert_title(packet: &[u8], title: &str) {
    assert_opf_title("", packet, None, title);
}

#[test]
fn the_title_comes_from_xmp_when_the_info_dictionary_has_none() {
    assert_title(&packet(&alt_title("Atlas &amp; Maps")), "Atlas &amp; Maps");
}

#[test]
fn the_info_title_wins_over_xmp() {
    assert_opf_title(
        "",
        &packet(&alt_title("From XMP")),
        Some("From Info"),
        "From Info",
    );
}

#[test]
fn a_plain_dc_title_element_is_read() {
    assert_title(&packet("<dc:title>Plain Title</dc:title>"), "Plain Title");
}

#[test]
fn a_packet_with_a_doctype_is_ignored() {
    let mut hostile = b"<!DOCTYPE x [<!ENTITY t \"Injected\">]>".to_vec();
    hostile.extend(packet(&alt_title("&t;")));
    assert_title(&hostile, "xmp-book");
}

#[test]
fn a_malformed_packet_is_ignored() {
    assert_title(b"<x:xmpmeta><dc:title>Broken", "xmp-book");
}

#[test]
fn an_oversized_packet_is_ignored() {
    let mut large = packet(&alt_title("Too Large"));
    large.extend(std::iter::repeat_n(b' ', 1024 * 1024));
    assert_title(&large, "xmp-book");
}

#[test]
fn a_deeply_nested_packet_is_ignored() {
    let nested = format!("{}{}", "<a>".repeat(200), "</a>".repeat(200));
    assert_title(
        &packet(&format!("{nested}{}", alt_title("Deep"))),
        "xmp-book",
    );
}

#[test]
fn a_packet_of_exactly_one_mebibyte_is_read() {
    let mut exact = packet(&alt_title("Exactly At The Bound"));
    exact.resize(1024 * 1024, b' ');
    assert_title(&exact, "Exactly At The Bound");
}

#[test]
fn text_before_the_root_element_is_ignored() {
    let clean = packet(&alt_title("Stray"));
    let after_header = clean.windows(2).position(|pair| pair == b"?>").unwrap() + 2;
    let mut stray = clean[..after_header].to_vec();
    stray.extend_from_slice(b"stray ");
    stray.extend_from_slice(&clean[after_header..]);
    assert_title(&stray, "xmp-book");
}

#[test]
fn other_properties_before_the_title_are_not_taken_for_it() {
    let creator = "<dc:creator><rdf:Seq><rdf:li>Some Author</rdf:li></rdf:Seq></dc:creator>";
    assert_title(
        &packet(&format!("{creator}{}", alt_title("Real Title"))),
        "Real Title",
    );
}

#[test]
fn a_compressed_packet_over_the_raw_size_bound_is_ignored() {
    let mut exact = packet(&alt_title("Compressed Too Large"));
    exact.resize(1024 * 1024, b' ');
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::none());
    encoder.write_all(&exact).unwrap();
    let stored = encoder.finish().unwrap();
    assert!(stored.len() > 1024 * 1024);
    assert_opf_title("/Filter /FlateDecode ", &stored, None, "xmp-book");
}

#[test]
fn text_after_a_plain_title_element_is_not_part_of_the_title() {
    let after = "<dc:description>Later Text</dc:description>";
    assert_title(
        &packet(&format!("<dc:title>Only This</dc:title>{after}")),
        "Only This",
    );
}

#[test]
fn only_the_first_language_alternative_is_the_title() {
    let alternatives = "<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">First</rdf:li><rdf:li xml:lang=\"fr\">Second</rdf:li></rdf:Alt></dc:title>";
    assert_title(&packet(alternatives), "First");
}

#[test]
fn a_cdata_title_is_read() {
    assert_title(
        &packet("<dc:title><![CDATA[Cdata Title]]></dc:title>"),
        "Cdata Title",
    );
}

#[test]
fn a_numeric_character_reference_in_the_title_is_resolved() {
    assert_title(&packet(&alt_title("Caf&#233; &#x41;")), "Café A");
}

#[test]
fn a_packet_without_a_title_is_ignored() {
    assert_title(&packet("<dc:creator>Some Author</dc:creator>"), "xmp-book");
}
