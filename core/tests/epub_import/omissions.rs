use super::support::*;

#[test]
fn scripts_svg_mathml_media_and_frames_are_dropped_with_counts() {
    let document = read_book(&[
        "<p>kept</p><script>alert(1)</script><svg xmlns=\"http://www.w3.org/2000/svg\"><text>hidden svg</text></svg><math xmlns=\"http://www.w3.org/1998/Math/MathML\"><mi>x</mi></math><audio src=\"a.mp3\"/><video><source src=\"v.mp4\"/></video><iframe src=\"https://example.org\"></iframe><object data=\"x.swf\">fallback</object><script>one</script>",
    ]);
    assert_eq!(paragraph_texts(&document), ["kept"]);
    let counts: Vec<_> = document
        .diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.construct.as_str(), diagnostic.message.as_str()))
        .collect();
    for (construct, count) in [
        ("script", "2 "),
        ("svg", "1 "),
        ("mathml", "1 "),
        ("audio or video", "2 "),
        ("embedded object", "2 "),
    ] {
        assert!(
            counts
                .iter()
                .any(|(name, message)| *name == construct && message.starts_with(count)),
            "{construct}: {counts:?}"
        );
    }
}

#[test]
fn style_sheets_scripts_in_head_and_forms_are_reported_without_losing_text() {
    let mut entries = book(&["<form><p>Name <input type=\"text\" value=\"x\"/></p></form>"]);
    entries[2] = entry(
        "OEBPS/ch1.xhtml",
        "<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>t</title><link rel=\"stylesheet\" href=\"s.css\"/><style>p{}</style><script src=\"x.js\"></script></head><body><form><p>Name <input type=\"text\" value=\"x\"/></p></form></body></html>",
    );
    entries.push(entry("OEBPS/x.js", "alert(1)"));
    let document = read_entries(&entries).expect("a script file in the package is only ignored");
    assert_eq!(paragraph_texts(&document), ["Name"]);
    let constructs = diagnostic_constructs(&document);
    for expected in ["styles", "script", "form"] {
        assert!(constructs.contains(&expected), "{expected}");
    }
}

#[test]
fn svg_and_non_xhtml_spine_items_are_skipped_with_a_count() {
    let mut entries = book(&["<p>text</p>"]);
    entries[1] = entry(
        "OEBPS/content.opf",
        opf(
            "3.0",
            "<dc:title>T</dc:title>",
            "<item id=\"c1\" href=\"ch1.xhtml\" media-type=\"application/xhtml+xml\"/><item id=\"cover\" href=\"cover.svg\" media-type=\"image/svg+xml\"/><item id=\"font\" href=\"f.otf\" media-type=\"font/otf\"/><item id=\"font2\" href=\"g.otf\" media-type=\"font/otf\"/><item id=\"remote\" href=\"https://example.org/r.css\" media-type=\"text/css\"/>",
            "<spine><itemref idref=\"cover\"/><itemref idref=\"c1\"/><itemref idref=\"font\"/><itemref idref=\"font2\"/></spine>",
        ),
    );
    entries.push(entry(
        "OEBPS/cover.svg",
        "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    ));
    entries.push(entry("OEBPS/f.otf", "font"));
    entries.push(entry("OEBPS/g.otf", "font"));
    let document = read_entries(&entries).expect("read");
    assert_eq!(paragraph_texts(&document), ["text"]);
    let counted = |construct: &str| {
        document
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.construct == construct)
            .map(|diagnostic| diagnostic.message.clone())
            .unwrap_or_default()
    };
    assert!(counted("svg").starts_with("1 "), "{}", counted("svg"));
    assert!(
        counted("non-text spine item").starts_with("2 "),
        "{}",
        counted("non-text spine item")
    );
    assert!(counted("remote resource").starts_with("1 "));
}

#[test]
fn form_controls_outside_a_form_are_counted_and_refused_as_a_loss() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "tasks.epub",
        &book(&["<ul><li><input type=\"checkbox\"/>Pay the invoice</li><li><input type=\"checkbox\" checked=\"checked\"/>Send the form</li></ul><p><button>Go</button><select><option>A</option></select></p>"]),
    );
    let options = |fail_on_loss| iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Markdown,
        fail_on_loss,
        ..Default::default()
    };
    let output = dir.path().join("tasks.md");
    iqleb_core::convert(&path, &output, &options(true), |_| {}).unwrap_err();
    assert!(!output.exists());
    let document = iqleb_core::convert(&path, &output, &options(false), |_| {})
        .unwrap()
        .document
        .unwrap();
    let forms: Vec<_> = document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "form")
        .collect();
    assert_eq!(forms.len(), 1);
    assert!(forms[0].message.starts_with("4 "), "{}", forms[0].message);
}

#[test]
fn a_book_without_form_controls_raises_no_form_warning() {
    let document = read_book(&["<ul><li>Pay the invoice</li></ul><p>Send the form</p>"]);
    assert!(!diagnostic_constructs(&document).contains(&"form"));
}
