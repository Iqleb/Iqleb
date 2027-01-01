use super::support::*;

#[test]
fn a_page_with_the_extension_of_another_format_is_named_inside_the_archive() {
    let page = png(2, 2);
    let (error, message) = refusal(&[("art/2.jpg", &page), ("10.png", &page)]);
    assert_eq!(
        message,
        "'book.cbz (page 2)' isn't valid — expected JPEG: the entry 'art/2.jpg' inside the archive holds PNG data; rename that entry to .png"
    );
    assert_eq!(error.kind(), "invalid-data");
    let fields: Vec<(&str, String)> = error
        .fields()
        .into_iter()
        .filter(|(key, _)| ["detailTag", "entry", "actual", "extension"].contains(key))
        .collect();
    let field = |key: &str| {
        fields
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(
        [
            field("detailTag"),
            field("entry"),
            field("actual"),
            field("extension")
        ],
        [
            Some("comic-page-holds-other-format"),
            Some("art/2.jpg"),
            Some("PNG"),
            Some("png")
        ]
    );
}

#[test]
fn a_hostile_page_name_is_escaped_and_cut_in_the_refusal() {
    let name = format!("a\n{}.jpg", "x".repeat(300));
    let (_, message) = refusal(&[(&name, &png(2, 2))]);
    let shown = format!("the entry 'a\\n{}…' inside the archive", "x".repeat(117));
    assert!(message.contains(&shown), "{message}");
}
