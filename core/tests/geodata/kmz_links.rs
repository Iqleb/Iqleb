use iqleb_core::OutputFormat;

use super::support::{convert_file, kmz, refusal, staged_bytes, text_of};

fn link(href: &str) -> String {
    format!("<NetworkLink><Link><href>{href}</href></Link></NetworkLink>")
}

fn document(body: &str) -> String {
    format!("<kml><Document>{body}</Document></kml>")
}

fn place(name: &str) -> String {
    format!(
        "<Placemark><name>{name}</name><Point><coordinates>1,2</coordinates></Point></Placemark>"
    )
}

fn csv(entries: &[(&str, &str)]) -> String {
    let staged = staged_bytes("links.kmz", &kmz(entries));
    text_of(&staged.input, OutputFormat::Csv, None)
}

fn dropped(entries: &[(&str, &str)]) -> Option<String> {
    let staged = staged_bytes("links.kmz", &kmz(entries));
    let (_, report) = convert_file(&staged.input, OutputFormat::Csv).unwrap();
    report
        .notes
        .into_iter()
        .find(|note| note.starts_with("not carried into the table"))
}

#[test]
fn a_link_to_an_entry_is_read_in_place() {
    let main = document(&format!(
        "{}{}<Folder><name>f</name>{}</Folder>{}",
        place("first"),
        link("layers/a.kml"),
        "<NetworkLink><Url><href> ./layers/b.KML </href></Url></NetworkLink>",
        place("last")
    ));
    let layer =
        "<kml><Document><name>layer</name><Placemark><name>a</name></Placemark></Document></kml>";
    let entries = [
        ("doc.kml", main.as_str()),
        ("layers/a.kml", layer),
        ("layers/b.KML", layer),
    ];
    assert_eq!(
        csv(&entries),
        "geometry,folder,name\nPOINT (1 2),,first\n,layer,a\n,f/layer,a\nPOINT (1 2),,last\n"
    );
    assert_eq!(dropped(&entries), None);
}

#[test]
fn a_relative_link_resolves_from_the_entry_that_holds_it() {
    let entries = [
        ("doc.kml", document(&link("layers/deep/a.kml"))),
        (
            "layers/deep/a.kml",
            document(&format!("{}{}", link("../b.kml"), link("b.kml"))),
        ),
        ("layers/b.kml", document(&place("above"))),
        ("layers/deep/b.kml", document(&place("beside"))),
        ("b.kml", document(&place("root"))),
    ];
    let entries = entries
        .each_ref()
        .map(|(name, text)| (*name, text.as_str()));
    assert_eq!(
        csv(&entries),
        "geometry,name\nPOINT (1 2),above\nPOINT (1 2),beside\n"
    );
}

#[test]
fn links_to_anything_else_stay_dropped() {
    let unmatched = ["", "missing.kml", "a.KML", "x/../../a.kml", "a.kml?x=1"];
    let named_like_an_entry = [
        "http://127.0.0.1:1/a.kml",
        "file:///a.kml",
        "//host/a.kml",
        "/a.kml",
        "../a.kml",
        "x\\a.kml",
        "a?b.kml",
        "a#b.kml",
        "nested.kmz",
    ];
    let hrefs = unmatched.iter().chain(&named_like_an_entry);
    let links: String = hrefs.map(|href| link(href)).collect();
    let main = document(&format!("{links}<NetworkLink/>{}", place("kept")));
    let layer = document(&place("a"));
    let mut entries = vec![("doc.kml", main.as_str()), ("a.kml", &layer)];
    entries.extend(named_like_an_entry.map(|name| (name, layer.as_str())));
    assert_eq!(csv(&entries), "geometry,name\nPOINT (1 2),kept\n");
    assert_eq!(
        dropped(&entries).unwrap(),
        "not carried into the table: 15 network links, 3 unlinked KML files"
    );
}

#[test]
fn what_a_followed_link_and_its_entry_hold_is_still_counted() {
    let main = document(
        "<NetworkLink><Region/><Link><href>a.kml</href></Link></NetworkLink><NetworkLink/>",
    );
    let layer = document("<Style/><GroundOverlay/>");
    assert_eq!(
        dropped(&[("doc.kml", &main), ("a.kml", &layer)]).unwrap(),
        "not carried into the table: 1 regions, 1 styles, 1 overlays, 1 network links"
    );
}

#[test]
fn a_link_cycle_is_refused() {
    let message = refusal(
        "cycle.kmz",
        &kmz(&[
            ("doc.kml", &document(&link("a.kml"))),
            ("a.kml", &document(&link("b/../doc.kml"))),
        ]),
    );
    assert!(message.contains("doc.kml"), "{message}");
    assert!(message.contains("links back to itself"), "{message}");
}

fn chain(links: usize, folders: usize, last_folders: usize) -> Vec<u8> {
    let entries: Vec<(String, String)> = (0..=links)
        .map(|at| {
            let body = if at == links {
                place("end")
            } else {
                link(&format!("{}.kml", at + 1))
            };
            let name = if at == 0 {
                "doc.kml".to_owned()
            } else {
                format!("{at}.kml")
            };
            let folders = if at == links { last_folders } else { folders };
            let nested = format!(
                "{}{body}{}",
                "<Folder>".repeat(folders),
                "</Folder>".repeat(folders)
            );
            (name, document(&nested))
        })
        .collect();
    let entries: Vec<(&str, &str)> = entries
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    kmz(&entries)
}

#[test]
fn links_are_followed_to_the_depth_limit_and_refused_past_it() {
    let staged = staged_bytes("deep.kmz", &chain(8, 0, 0));
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, None),
        "geometry,name\nPOINT (1 2),end\n"
    );
    let message = refusal("deeper.kmz", &chain(9, 0, 0));
    assert!(
        message.contains("network links nested deeper than 8 levels"),
        "{message}"
    );
}

#[test]
fn linked_documents_share_one_element_nesting_limit() {
    for (links, folders) in [(1, 60), (2, 39)] {
        let staged = staged_bytes("deep.kmz", &chain(links, folders, folders));
        assert_eq!(
            text_of(&staged.input, OutputFormat::Csv, None),
            "geometry,name\nPOINT (1 2),end\n"
        );
        let message = refusal("deeper.kmz", &chain(links, folders, folders + 1));
        assert!(message.contains("nested deeper than 128"), "{message}");
    }
    assert!(refusal("all.kmz", &chain(8, 123, 123)).contains("nested deeper than 128"));
}

#[test]
fn a_damaged_linked_entry_is_refused_by_name() {
    let main = document(&link("layers/a.kml"));
    for (layer, cause) in [
        ("<kml>", "before every element is closed"),
        ("<gpx/>", "not <kml>"),
        ("", "no root element"),
    ] {
        let message = refusal(
            "damaged.kmz",
            &kmz(&[("doc.kml", main.as_str()), ("layers/a.kml", layer)]),
        );
        assert!(message.contains("layers/a.kml"), "{message}");
        assert!(message.contains(cause), "{message}");
    }
}

#[test]
fn an_entry_longer_than_its_declared_size_is_refused() {
    let mut bytes = kmz(&[("doc.kml", &format!("<kml/>{}", " ".repeat(5000)))]);
    let central = bytes
        .windows(4)
        .position(|window| window == b"PK\x01\x02")
        .unwrap();
    bytes[central + 24..central + 28].copy_from_slice(&6u32.to_le_bytes());
    let message = refusal("short.kmz", &bytes);
    assert!(
        message.contains("larger than its declared uncompressed size"),
        "{message}"
    );
}
