use super::support::*;

#[test]
fn macros_and_scripts_are_refused() {
    for entry in ["Basic/Standard/Module1.xml", "Scripts/python/run.py"] {
        let odp = Odp::slides(&page("A", "")).with_extra(entry, "<x/>");
        assert_eq!(refusal(&odp).0, "active-content", "{entry}");
    }
}

#[test]
fn doctype_and_entities_are_refused() {
    let mut odp = Odp::slides(&page("A", ""));
    odp.content = format!(
        "<?xml version=\"1.0\"?><!DOCTYPE x [<!ENTITY e \"boom\">]>{}",
        odp.content.split_once("?>").unwrap().1
    );
    assert!(!refusal(&odp).1.is_empty());
}

#[test]
fn other_opendocument_types_and_non_packages_are_refused() {
    let mut odp = Odp::slides(&page("A", ""));
    odp.mimetype = "application/vnd.oasis.opendocument.text".to_owned();
    assert_eq!(refusal(&odp).0, "unsupported-content");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("not.odp");
    std::fs::write(&path, b"plain text, not a zip").unwrap();
    assert!(iqleb_core::rich_content::read_odp(&path).is_err());
}

#[test]
fn page_and_shape_counts_are_limited() {
    let pages: String = (0..10_001)
        .map(|index| page(&index.to_string(), ""))
        .collect();
    let (code, message) = refusal(&Odp::slides(&pages));
    assert_eq!(code, "limit-exceeded", "{message}");
    let shapes = "<draw:rect svg:width=\"1cm\" svg:height=\"1cm\"/>".repeat(5_001);
    let (code, message) = refusal(&Odp::slides(&page("A", &shapes)));
    assert_eq!(code, "limit-exceeded", "{message}");
}

#[test]
fn deep_group_nesting_is_limited() {
    let open = "<draw:g>".repeat(20);
    let close = "</draw:g>".repeat(20);
    let (code, _) = refusal(&Odp::slides(&page(
        "A",
        &format!("{open}<draw:rect svg:width=\"1cm\" svg:height=\"1cm\"/>{close}"),
    )));
    assert_eq!(code, "limit-exceeded");
}

#[test]
fn missing_content_xml_is_refused() {
    let odp = Odp::slides(&page("A", ""));
    let mut bytes = odp.bytes();
    let position = bytes
        .windows(11)
        .position(|window| window == b"content.xml")
        .unwrap();
    bytes[position] = b'x';
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.odp");
    std::fs::write(&path, bytes).unwrap();
    assert!(iqleb_core::rich_content::read_odp(&path).is_err());
}
