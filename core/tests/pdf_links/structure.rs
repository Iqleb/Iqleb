use iqleb_core::rich_content::HeadingLevel;

use super::support::{
    document, line, links, paragraphs, pdf, plain, span, texts, uri_annotation, EXAMPLE,
};

fn tagged(roles: &[&str], content: &str, annots: &[String]) -> Vec<u8> {
    let objects: Vec<String> = roles.iter().map(|role| (*role).to_owned()).collect();
    pdf(content, "/StructTreeRoot 6 0 R", &objects, annots)
}

#[test]
fn a_link_over_text_spanning_two_lines_survives_the_line_merge() {
    let roles = [
        "<< /Type /StructTreeRoot /K [7 0 R] >>",
        "<< /S /L /P 6 0 R /Pg 3 0 R /K [8 0 R] >>",
        "<< /S /LI /P 7 0 R /Pg 3 0 R /K [9 0 R] >>",
        "<< /S /LBody /P 8 0 R /Pg 3 0 R /K [0 1] >>",
    ];
    let content = format!(
        "/LBody <</MCID 0>> BDC {} EMC\n/LBody <</MCID 1>> BDC {} EMC\n",
        line(700, "- read the long link"),
        line(686, "text continues here")
    );
    let annots = [
        uri_annotation(span(700, 16, 20), EXAMPLE),
        uri_annotation(span(686, 0, 4), EXAMPLE),
    ]
    .map(String::from);

    let document = document(&tagged(&roles, &content, &annots));

    assert_eq!(texts(&document), ["read the long link text continues here"]);
    assert_eq!(
        links(&document),
        [("link text".to_owned(), EXAMPLE.to_owned())]
    );
}

#[test]
fn a_link_in_a_tagged_list_item_keeps_its_run_after_the_marker_cut() {
    let roles = [
        "<< /Type /StructTreeRoot /K [7 0 R] >>",
        "<< /S /L /P 6 0 R /Pg 3 0 R /K [8 0 R] >>",
        "<< /S /LI /P 7 0 R /Pg 3 0 R /K [9 0 R] >>",
        "<< /S /LBody /P 8 0 R /Pg 3 0 R /K [0] >>",
    ];
    let content = format!("/LBody <</MCID 0>> BDC {} EMC\n", line(700, "- first item"));
    let annots = [uri_annotation(span(700, 0, 12), EXAMPLE)].map(String::from);

    let document = document(&tagged(&roles, &content, &annots));

    let items = paragraphs(&document);
    assert_eq!(items.len(), 1);
    assert!(items[0].list.is_some());
    assert_eq!(texts(&document), ["first item"]);
    assert_eq!(
        links(&document),
        [("first item".to_owned(), EXAMPLE.to_owned())]
    );
}

#[test]
fn a_link_in_an_inferred_list_item_keeps_its_run_after_the_marker_cut() {
    let content = format!(
        "{}{}",
        line(700, "- first item"),
        line(686, "- second item")
    );
    let annots = [uri_annotation(span(686, 2, 13), EXAMPLE)].map(String::from);

    let document = document(&plain(&content, &annots));

    assert!(paragraphs(&document).iter().all(|item| item.list.is_some()));
    assert_eq!(texts(&document), ["first item", "second item"]);
    assert_eq!(
        links(&document),
        [("second item".to_owned(), EXAMPLE.to_owned())]
    );
}

#[test]
fn a_link_in_a_heading_stays_in_the_heading() {
    let roles = [
        "<< /Type /StructTreeRoot /K [7 0 R] >>",
        "<< /S /H1 /P 6 0 R /Pg 3 0 R /K 0 >>",
    ];
    let content = format!(
        "/H1 <</MCID 0>> BDC {} EMC\n{}",
        line(700, "Chapter one"),
        line(680, "Body text")
    );
    let annots = [uri_annotation(span(700, 8, 11), EXAMPLE)].map(String::from);

    let document = document(&tagged(&roles, &content, &annots));

    let headings: Vec<_> = paragraphs(&document)
        .into_iter()
        .filter(|paragraph| paragraph.style.heading == Some(HeadingLevel::Level1))
        .collect();
    assert_eq!(headings.len(), 1);
    assert_eq!(links(&document), [("one".to_owned(), EXAMPLE.to_owned())]);
    assert_eq!(texts(&document), ["Chapter one", "Body text"]);
}
