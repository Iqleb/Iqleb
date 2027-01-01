use super::support::*;

fn with_mimetype(mimetype: &str) -> Package {
    let mut package = Package::body("", "<text:p>x</text:p>");
    package.mimetype = mimetype.to_owned();
    package
}

#[test]
fn whitespace_around_the_mimetype_is_ignored() {
    let document = with_mimetype("application/vnd.oasis.opendocument.text\r\n \n")
        .read()
        .expect("read");
    assert_eq!(paragraph_texts(&document), ["x"]);
}

#[test]
fn web_and_template_text_packages_are_read() {
    for mimetype in [
        "application/vnd.oasis.opendocument.text-web",
        "application/vnd.oasis.opendocument.text-template",
    ] {
        let document = with_mimetype(mimetype).read().expect("read");
        assert_eq!(paragraph_texts(&document), ["x"], "{mimetype}");
    }
}
