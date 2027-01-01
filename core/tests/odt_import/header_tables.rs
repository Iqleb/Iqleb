use super::support::*;

const HEADER: &str = "<style:master-page style:name=\"Standard\"><style:header><text:p>Letter head</text:p><table:table><table:table-row><table:table-cell><text:p>Acme</text:p></table:table-cell><table:table-cell><text:p/></table:table-cell><table:table-cell><text:p>Tel 5</text:p></table:table-cell></table:table-row></table:table></style:header><style:footer><table:table><table:table-row><table:table-cell><text:p/></table:table-cell></table:table-row></table:table></style:footer></style:master-page>";

#[test]
fn the_text_of_a_table_in_a_page_header_is_kept_and_reported() {
    let mut package = Package::body("", "<text:p>Body</text:p>");
    package.styles = Some(styles("", HEADER));
    let document = package.read().expect("the document reads");
    let section = &document.sections[0];
    let id = section.headers.default.as_ref().expect("a header");
    let kept: Vec<String> = document.header_footers[id]
        .paragraphs
        .iter()
        .map(text)
        .collect();
    assert_eq!(kept, ["Letter head", "Acme", "Tel 5"]);
    assert!(section.footers.default.is_none());
    let messages: Vec<&str> = document
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        messages,
        ["1 table(s) in a page header or footer were written as paragraphs."]
    );
}
