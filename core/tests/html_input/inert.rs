use super::support::{blocks, count, document, paragraphs, text, texts};
use iqleb_core::rich_content::DocumentBlock;

const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

#[test]
fn active_content_is_removed_counted_and_never_kept() {
    let doc = document(
        "<body onload=run()><p onclick=a() onmouseover=b()>text</p>\
         <script>alert(1)</script><script src=x.js></script><style>p{}</style>\
         <iframe src=http://example.com>frame text</iframe><embed src=x><template><b>t</b></template>\
         <svg><title>vector</title><text>drawn</text></svg></body>",
    );
    assert_eq!(texts(&doc), ["text"]);
    assert_eq!(count(&doc, "scripts"), 2);
    assert_eq!(count(&doc, "style sheets"), 1);
    assert_eq!(count(&doc, "embedded content"), 3);
    assert_eq!(count(&doc, "templates"), 1);
    assert_eq!(count(&doc, "event attributes"), 3);
}

#[test]
fn form_text_is_kept_and_controls_are_counted() {
    let doc = document(
        "<form action=http://example.com><label>Name <input name=n></label>\
         <select><option>One</option></select><textarea>typed</textarea><button>Go</button></form>",
    );
    let joined = texts(&doc).join("|");
    for word in ["Name", "One", "typed", "Go"] {
        assert!(joined.contains(word), "{joined}");
    }
    assert_eq!(count(&doc, "forms"), 5);
}

#[test]
fn only_inert_links_survive() {
    let doc = document(
        "<p><a href='https://example.com/a' title=' Tip '>web</a> \
         <a href='mailto:me@example.com'>mail</a> <a href='#top'>top</a> \
         <a href='javascript:alert(1)'>js</a> <a href='data:text/html,x'>data</a> \
         <a href='relative.html'>rel</a> <a href='file:///etc/passwd'>file</a> <a name=x>anchor</a></p>",
    );
    let runs = &paragraphs(&doc)[0].runs;
    let linked: Vec<_> = runs
        .iter()
        .filter_map(|run| {
            run.link
                .as_ref()
                .map(|link| (run.text.as_str(), link.target.as_str()))
        })
        .collect();
    assert_eq!(
        linked,
        [
            ("web", "https://example.com/a"),
            ("mail", "mailto:me@example.com"),
            ("top", "#top")
        ]
    );
    assert_eq!(runs[0].link.as_ref().unwrap().title.as_deref(), Some("Tip"));
    assert_eq!(
        text(paragraphs(&doc)[0]),
        "web mail top js data rel file anchor"
    );
    assert_eq!(count(&doc, "unsafe hyperlink target"), 4);
}

#[test]
fn remote_images_are_dropped_and_embedded_pngs_are_kept() {
    let doc = document(format!(
        "<p>before<img src='http://example.com/a.png' alt='Remote'>after</p>\
         <img src='data:image/png;base64,{PIXEL}' alt='Pixel' title='Tiny'>\
         <img src='data:image/gif;base64,R0lGODlhAQABAAAAACw=' alt='Gif'>\
         <img src='data:image/png;base64,AAAA' alt='Broken'>",
    ));
    let images: Vec<_> = blocks(&doc)
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Image(image) => Some(image),
            _ => None,
        })
        .collect();
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].alt_text.as_deref(), Some("Pixel"));
    assert_eq!(images[0].description.as_deref(), Some("Tiny"));
    assert_eq!(doc.media.len(), 1);
    assert_eq!(doc.media.values().next().unwrap().media_type, "image/png");
    assert_eq!(count(&doc, "images"), 3);
    let joined = texts(&doc).join("|");
    assert!(joined.contains("Remote") && joined.contains("Gif") && joined.contains("Broken"));
}
