use super::support::*;
use iqleb_core::rich_content::{
    write_html, DocumentBlock, InlineImage, Paragraph, Run, MAX_HTML_IMAGES_TOTAL_BYTES,
    MAX_HTML_IMAGE_BYTES,
};

#[test]
fn supported_images_are_embedded_as_data_uris() {
    let (document, media) = with_media(Default::default(), "m1", "image/png", PNG.to_vec());
    let mut document = document;
    document.sections.push(Default::default());
    document.sections[0].blocks = vec![image_block(&media, Some("A \"quoted\" <b>"))];
    let report = write_html(&document, "f").unwrap();
    assert!(report.html.contains(
        "<figure><img src=\"data:image/png;base64,iVBORw0KGgo=\" alt=\"A &quot;quoted&quot; &lt;b&gt;\"></figure>"
    ));
    assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
    assert_inert(&report.html);
}

#[test]
fn base64_padding_is_exact() {
    for (bytes, encoded) in [
        (&b"GIF89aM"[..], "R0lGODlhTQ=="),
        (b"GIF89aMa", "R0lGODlhTWE="),
        (b"GIF89aMan", "R0lGODlhTWFu"),
        (b"GIF89aMany", "R0lGODlhTWFueQ=="),
    ] {
        let (mut document, media) =
            with_media(Default::default(), "m", "image/gif", bytes.to_vec());
        document.sections.push(Default::default());
        document.sections[0].blocks = vec![image_block(&media, None)];
        assert!(
            render(&document).contains(&format!("data:image/gif;base64,{encoded}\"")),
            "{encoded}"
        );
    }
}

#[test]
fn unsupported_media_types_are_omitted_with_a_note() {
    for media_type in [
        "image/svg+xml",
        "text/html",
        "application/pdf",
        "image/x-unknown",
    ] {
        let (mut document, media) =
            with_media(Default::default(), "m", media_type, b"<svg/>".to_vec());
        document.sections.push(Default::default());
        document.sections[0].blocks = vec![image_block(&media, Some("diagram"))];
        let report = write_html(&document, "f").unwrap();
        assert!(!report.html.contains(";base64,"), "{media_type}");
        assert!(report
            .html
            .contains("<p class=\"note\" dir=\"ltr\">[image omitted: diagram]</p>"));
        assert_eq!(count_of(&report.diagnostics, "image"), 1);
        assert_inert(&report.html);
    }
}

#[test]
fn an_image_over_the_per_image_cap_is_omitted() {
    let (mut document, media) = with_media(
        Default::default(),
        "big",
        "image/png",
        signed(PNG, MAX_HTML_IMAGE_BYTES + 1),
    );
    document.sections.push(Default::default());
    document.sections[0].blocks = vec![image_block(&media, None)];
    let report = write_html(&document, "f").unwrap();
    assert!(report.html.contains("[image omitted]"));
    assert_eq!(count_of(&report.diagnostics, "image"), 1);
}

#[test]
fn images_beyond_the_total_cap_are_omitted_in_order() {
    let size = MAX_HTML_IMAGES_TOTAL_BYTES / 5 + 1;
    let mut document = iqleb_core::rich_content::Document::default();
    let mut blocks = Vec::new();
    for index in 0..6 {
        let (next, media) = with_media(
            document,
            &format!("m{index}"),
            "image/jpeg",
            signed(JPEG, size),
        );
        document = next;
        blocks.push(image_block(&media, None));
    }
    document.sections.push(Default::default());
    document.sections[0].blocks = blocks;
    let report = write_html(&document, "f").unwrap();
    assert_eq!(report.html.matches("<img ").count(), 4);
    assert_eq!(report.html.matches("[image omitted]").count(), 2);
    assert_eq!(count_of(&report.diagnostics, "image"), 2);
}

#[test]
fn flipped_and_rotated_images_are_counted() {
    let (mut document, media) = with_media(
        Default::default(),
        "m",
        "image/webp",
        b"RIFF\0\0\0\0WEBP".to_vec(),
    );
    let DocumentBlock::Image(mut image) = image_block(&media, None) else {
        unreachable!()
    };
    image.flip_horizontal = true;
    image.rotation_degrees = 90;
    document.sections.push(Default::default());
    document.sections[0].blocks = vec![DocumentBlock::Image(image)];
    let report = write_html(&document, "f").unwrap();
    assert_eq!(count_of(&report.diagnostics, "image transform"), 1);
}

#[test]
fn inline_images_become_text_and_are_counted() {
    let run = |alt: Option<&str>| Run {
        image: Some(InlineImage {
            alt_text: alt.map(str::to_owned),
            description: None,
        }),
        ..Run::default()
    };
    let document = document_of(vec![DocumentBlock::Paragraph(Paragraph {
        runs: vec![run(Some("logo <1>")), run(None)],
        ..Paragraph::default()
    })]);
    let report = write_html(&document, "f").unwrap();
    assert!(
        report.html.contains("[image: logo &lt;1&gt;][image]"),
        "{}",
        report.html
    );
    assert_eq!(count_of(&report.diagnostics, "inline image"), 2);
}

#[test]
fn a_zero_byte_image_is_omitted_with_a_note() {
    let (mut document, media) = with_media(Default::default(), "m", "image/png", Vec::new());
    document.sections.push(Default::default());
    document.sections[0].blocks = vec![image_block(&media, Some("blank"))];
    let report = write_html(&document, "f").unwrap();
    assert!(!report.html.contains("<img "), "{}", report.html);
    assert!(report
        .html
        .contains("<p class=\"note\" dir=\"ltr\">[image omitted: blank]</p>"));
    assert_eq!(count_of(&report.diagnostics, "empty image"), 1);
    let empty = report
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.construct == "empty image")
        .unwrap();
    assert_eq!(empty.reason.as_ref().unwrap().id, "html-write-image-empty");
    assert!(empty.message.contains("no bytes"), "{}", empty.message);
}
