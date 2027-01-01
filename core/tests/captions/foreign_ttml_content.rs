use iqleb_core::subtitle::{parse_ttml, Construct};

use super::support::{count, text};

fn read(cue: &str) -> (String, u64) {
    let source = format!(
        "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:tt=\"http://www.w3.org/ns/ttml\" xmlns:ttm=\"http://www.w3.org/ns/ttml#metadata\" xmlns:x=\"urn:x\"><body><div><p begin=\"1s\" end=\"2s\">{cue}</p></div></body></tt>"
    );
    let captions = parse_ttml(&source).unwrap();
    (
        text(&captions.cues[0].spans),
        count(&captions, Construct::Metadata),
    )
}

#[test]
fn metadata_elements_inside_a_cue_are_not_its_text() {
    let cue = "<ttm:desc>translator <span>note</span></ttm:desc><ttm:title>T</ttm:title><ttm:agent/>Hello";
    assert_eq!(read(cue), ("Hello".to_owned(), 3));
}

#[test]
fn elements_of_other_namespaces_inside_a_cue_are_not_its_text() {
    let cue = "Hello<x:data>123</x:data> <data xmlns=\"urn:y\">456</data>world";
    assert_eq!(read(cue), ("Hello world".to_owned(), 2));
}

#[test]
fn ttml_elements_keep_their_text_with_or_without_a_prefix() {
    let cue = "<tt:span>one</tt:span><tt:br/><span xmlns=\"http://www.w3.org/ns/ttml\">two</span> <unknown>three</unknown> <u:kept>four</u:kept>";
    assert_eq!(read(cue), ("one\ntwo three four".to_owned(), 0));
}

#[test]
fn the_namespace_of_the_document_is_its_own() {
    let source = "<a:tt xmlns:a=\"http://www.w3.org/2006/04/ttaf1\"><a:body><a:div><a:p begin=\"1s\" end=\"2s\">A <a:span>B</a:span><a:br/>C</a:p></a:div></a:body></a:tt>";
    let captions = parse_ttml(source).unwrap();
    assert_eq!(text(&captions.cues[0].spans), "A B\nC");
    assert_eq!(count(&captions, Construct::Metadata), 0);
}

#[test]
fn a_prefix_bound_to_ttml_again_is_no_longer_foreign() {
    let cue =
        "<q:a xmlns:q=\"urn:q\">no</q:a><q:span xmlns:q=\"http://www.w3.org/ns/ttml\">yes</q:span>";
    assert_eq!(read(cue), ("yes".to_owned(), 1));
}
