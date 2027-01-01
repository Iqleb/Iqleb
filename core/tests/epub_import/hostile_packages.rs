use super::support::*;

#[test]
fn path_traversal_in_entry_names_and_references_is_refused() {
    let mut entries = book(&["<p>x</p>"]);
    entries.push(entry("../evil.xhtml", "<html/>"));
    assert_eq!(refusal(&entries).0, "unsafe-path");

    let mut entries = book(&["<p>x</p>"]);
    entries[0] = entry(
        "META-INF/container.xml",
        CONTAINER.replace("OEBPS/content.opf", "../content.opf"),
    );
    assert_eq!(refusal(&entries).0, "unsafe-path");

    let (manifest, spine) = chapter_manifest(1);
    let mut entries = book(&["<p>x</p>"]);
    entries[1] = entry(
        "OEBPS/content.opf",
        opf(
            "3.0",
            "<dc:title>t</dc:title>",
            &manifest.replace("ch1.xhtml", "../../etc/passwd"),
            &spine,
        ),
    );
    assert_eq!(refusal(&entries).0, "unsafe-path");

    let mut entries = book(&["<p>x</p>"]);
    entries.push(entry("OEBPS/a\\b.xhtml", "<html/>"));
    assert_eq!(refusal(&entries).0, "unsafe-path");
}

#[test]
fn an_image_reference_that_leaves_the_package_is_counted_not_read() {
    let document = read_book(&["<p>t</p><img src=\"../../../etc/passwd.png\"/>"]);
    assert!(diagnostic_constructs(&document).contains(&"missing image"));
    assert!(document.media.is_empty());
}

#[test]
fn external_entities_and_custom_entities_are_refused() {
    let hostile = [
        "<?xml version=\"1.0\"?><!DOCTYPE html [<!ENTITY xxe SYSTEM \"file:///etc/passwd\">]><html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>&xxe;</p></body></html>",
        "<?xml version=\"1.0\"?><!DOCTYPE html [<!ENTITY a \"aaaa\"><!ENTITY b \"&a;&a;&a;&a;\">]><html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>&b;</p></body></html>",
        "<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><body><p>&undefinedentity;</p></body></html>",
    ];
    for body in hostile {
        let mut entries = book(&["<p>x</p>"]);
        entries[2] = entry("OEBPS/ch1.xhtml", body);
        let (code, message) = refusal(&entries);
        assert_eq!(code, "unsupported-feature", "{message}");
    }
    let mut entries = book(&["<p>x</p>"]);
    entries[0] = entry(
        "META-INF/container.xml",
        format!(
            "<?xml version=\"1.0\"?><!DOCTYPE c [<!ENTITY xxe SYSTEM \"file:///etc/passwd\">]>{}",
            CONTAINER.trim_start_matches("<?xml version=\"1.0\"?>")
        ),
    );
    assert_eq!(refusal(&entries).0, "unsupported-feature");
}

#[test]
fn pathological_nesting_is_refused_within_the_depth_limit() {
    let deep = "<div>".repeat(200) + "x" + &"</div>".repeat(200);
    let mut entries = book(&["<p>x</p>"]);
    entries[2] = entry("OEBPS/ch1.xhtml", xhtml(&deep));
    let (code, message) = refusal(&entries);
    assert_eq!(code, "limit-exceeded", "{message}");
}

#[test]
fn a_zip_bomb_is_refused_before_it_is_read() {
    let mut entries = book(&["<p>x</p>"]);
    entries.push(entry("OEBPS/bomb.bin", vec![0u8; 80 * 1024 * 1024]));
    let (code, message) = refusal(&entries);
    assert_eq!(code, "limit-exceeded", "{message}");
}

#[test]
fn executable_entries_are_refused_but_script_files_are_only_ignored() {
    let mut entries = book(&["<p>x</p>"]);
    entries.push(entry("OEBPS/run.exe", "MZ"));
    assert_eq!(refusal(&entries).0, "active-content");

    let mut entries = book(&["<p>x</p>"]);
    entries.push(entry("OEBPS/behaviour.js", "alert(1)"));
    assert!(read_entries(&entries).is_ok());
}

#[test]
fn text_beyond_the_element_depth_in_an_unreferenced_part_is_still_bounded() {
    let deep = "<a>".repeat(100) + &"</a>".repeat(100);
    let mut entries = book(&["<p>x</p>"]);
    entries.push(entry("OEBPS/orphan.xhtml", xhtml(&deep)));
    assert_eq!(refusal(&entries).0, "limit-exceeded");
}

fn family(body: &str, name: &str) -> Vec<Entry> {
    let mut entries = book(&[body]);
    for entry in &mut entries {
        if entry.name == "OEBPS/ch1.xhtml" {
            entry.name = format!("OEBPS/{name}");
        } else if entry.name == "OEBPS/content.opf" {
            let opf = String::from_utf8(entry.bytes.clone()).expect("UTF-8 package document");
            entry.bytes = opf.replace("ch1.xhtml", name).into_bytes();
        }
    }
    entries
}

#[test]
fn every_content_document_passes_the_validation() {
    for body in ["<p>&undefinedentity;</p>", &"<div>".repeat(200)] {
        let body = format!("{body}{}", "</div>".repeat(body.matches("<div>").count()));
        let expected = refusal(&family(&body, "ch1.xhtml"));
        for name in ["ch1.xht", "ch1", "ch1.txt"] {
            let (code, message) = refusal(&family(&body, name));
            assert_eq!(
                (code, message),
                (expected.0, expected.1.replace("ch1.xhtml", name)),
                "{name}"
            );
        }
    }
}

#[test]
fn a_valid_content_document_still_reads() {
    let body = "<h1>One</h1><p>caf&eacute; &amp; bar</p>";
    let expected = read_entries(&family(body, "ch1.xhtml")).expect("read the book");
    for name in ["ch1.xht", "ch1", "ch1.txt"] {
        assert_eq!(
            read_entries(&family(body, name)).expect("read the book"),
            expected,
            "{name}"
        );
    }
}
