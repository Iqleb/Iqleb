use super::support::{document, paragraphs, pdf, span, uri_annotation, EXAMPLE};

const OBJECTS: [&str; 2] = [
    "<< /Type /StructTreeRoot /K [7 0 R] >>",
    "<< /S /H1 /P 6 0 R /Pg 3 0 R /K 0 >>",
];

fn heading_runs(first: &str, second: &str, annots: &[String]) -> Vec<(String, bool)> {
    let content = format!(
        "/H1 <</MCID 0>> BDC BT /F1 10 Tf 72 700 Td ({first}) Tj ET BT /F1 10 Tf 72 686 Td ({second}) Tj ET EMC\n"
    );
    let extras = OBJECTS.map(str::to_owned);
    let document = document(&pdf(&content, "/StructTreeRoot 6 0 R", &extras, annots));
    let paragraph = paragraphs(&document)
        .into_iter()
        .find(|paragraph| paragraph.style.heading.is_some())
        .expect("the wrapped heading is one paragraph");
    paragraph
        .runs
        .iter()
        .map(|run| (run.text.clone(), run.link.is_some()))
        .collect()
}

fn link_over(y: u32, from: usize, to: usize) -> String {
    uri_annotation(span(y, from, to), EXAMPLE)
}

#[test]
fn a_link_ending_a_wrapped_heading_line_keeps_its_text_and_the_joining_space_goes_after_it() {
    let runs = heading_runs("First heading link", "and more", &[link_over(700, 14, 18)]);

    assert_eq!(
        runs,
        [
            ("First heading ".to_owned(), false),
            ("link".to_owned(), true),
            (" and more".to_owned(), false),
        ]
    );
}
