use super::support::*;

#[test]
fn pep_and_rfc_roles_name_and_link_the_document() {
    let document = rst("See :PEP:`287`, :pep:`8#naming-conventions` and :RFC:`2822#section1`.\n");
    assert_eq!(plain(&document), "See PEP 287, PEP 8 and RFC 2822.");
    assert_eq!(
        markdown(&document),
        "See [PEP 287](<https://peps.python.org/pep-0287>), \
         [PEP 8](<https://peps.python.org/pep-0008#naming-conventions>) and \
         [RFC 2822](<https://tools.ietf.org/html/rfc2822.html#section1>)."
    );
}

#[test]
fn a_pep_number_is_shown_as_it_is_written() {
    let document = rst("`008`:pep: and :rfc:`0822`\n");
    assert_eq!(plain(&document), "PEP 008 and RFC 822");
    assert!(markdown(&document).contains("pep-0008>"));
}

#[test]
fn a_number_that_names_no_document_stays_plain_text() {
    let document = rst(":pep:`10000`, :rfc:`0` and :pep:`Style guide <8>`\n");
    assert_eq!(plain(&document), "10000, 0 and Style guide");
    assert!(!markdown(&document).contains("https"));
}
