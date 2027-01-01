use super::super::transfer::{base64_decode, base64_encode};
use super::super::{mbox, parse, read_mail_bytes, Control, MailKind};
use super::{render, EMBED_STEPS};
use crate::rich_content::{DocumentBlock, MAX_HTML_IMAGES_TOTAL_BYTES};

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

fn message(pages: usize, images: usize) -> Vec<u8> {
    let mut text = "Subject: s\nContent-Type: multipart/related; boundary=b\n\n".to_owned();
    for page in 0..pages {
        text.push_str(&format!(
            "--b\nContent-Type: text/html\n\n<p>page {page}</p><img src=\"cid:image{}\">\n",
            page % images
        ));
    }
    for image in 0..images {
        text.push_str(&format!(
            "--b\nContent-Type: image/png\nContent-ID: <image{image}>\nContent-Transfer-Encoding: base64\n\n{PNG}\n"
        ));
    }
    text.push_str("--b--\n");
    text.into_bytes()
}

fn steps(work: impl FnOnce()) -> usize {
    EMBED_STEPS.set(0);
    work();
    EMBED_STEPS.get()
}

#[test]
fn the_first_family_grows_linearly() {
    let work = |count: usize| {
        let bytes = message(count, count);
        steps(|| {
            read_mail_bytes(&bytes, MailKind::Eml, &|| false).expect("mail");
        })
    };
    let (small, large) = (work(8), work(64));
    assert!(small > 0);
    assert!(large <= 9 * small, "{small} steps grew to {large}");
}

#[test]
fn the_second_family_takes_no_steps() {
    let bytes = message(8, 1);
    let stop = || false;
    let control = Control::new(&stop);
    let single = mbox::single(&bytes);
    let (headers, collected) = parse(&single, &control).expect("parts");
    let mut rendered = render(None, &headers, Default::default(), &control).expect("headers");
    rendered.embedded_bytes = MAX_HTML_IMAGES_TOTAL_BYTES;
    rendered
        .html(1, 0, &collected.texts[0], &collected.inlines, &control)
        .expect("page");
    let spent = steps(|| {
        for (index, text) in collected.texts.iter().enumerate().skip(1) {
            rendered
                .html(1, index, text, &collected.inlines, &control)
                .expect("page");
        }
    });
    assert_eq!(spent, 0);
    assert!(rendered.media.is_empty());
}

#[test]
fn every_page_shows_its_own_image() {
    let report = read_mail_bytes(&message(5, 3), MailKind::Eml, &|| false).expect("mail");
    let images = report.document.sections[0]
        .blocks
        .iter()
        .filter(|block| matches!(block, DocumentBlock::Image(_)))
        .count();
    assert_eq!(images, 5);
}

fn shown(parts: &[(&str, &str)]) -> Vec<Vec<u8>> {
    let mut text =
        "Content-Type: multipart/related; boundary=b\n\n--b\nContent-Type: text/html\n\n<img src=\"cid:one\">\n"
            .to_owned();
    for (kind, body) in parts {
        text.push_str(&format!(
            "--b\nContent-Type: {kind}\nContent-ID: <one>\nContent-Transfer-Encoding: base64\n\n{body}\n"
        ));
    }
    text.push_str("--b--\n");
    let report = read_mail_bytes(text.as_bytes(), MailKind::Eml, &|| false).expect("mail");
    report
        .document
        .media
        .into_values()
        .map(|media| media.bytes)
        .collect()
}

#[test]
fn the_last_usable_image_of_a_name_is_shown() {
    let first = base64_decode(PNG.as_bytes(), usize::MAX).expect("base64");
    let mut second = first.clone();
    second.extend([0; 3]);
    let longer = base64_encode(&second);
    assert_eq!(
        shown(&[("image/png", PNG), ("image/png", &longer)]),
        [second]
    );
    assert_eq!(shown(&[("image/png", PNG), ("image/gif", PNG)]), [first]);
}

fn held(parts: usize) -> u64 {
    let page = "<p><a href=\"https://example.org/\">a<b>b</b>c</a></p>".repeat(20);
    let part = format!("--b\nContent-Type: text/html\n\n{page}\n");
    let text = format!(
        "Subject: s\nContent-Type: multipart/mixed; boundary=b\n\n{}--b--\n",
        part.repeat(parts)
    );
    let control = Control::new(&|| false);
    let (headers, collected) = parse(text.as_bytes(), &control).expect("mail");
    let before = control.budget.used();
    render(None, &headers, collected, &control).expect("render");
    control.budget.used() - before
}

#[test]
fn the_rendered_message_is_charged() {
    let (small, large) = (held(4), held(32));
    let runs = 4 * 20 * 3 * size_of::<crate::rich_content::Run>() as u64;
    assert!(small >= runs, "{small}");
    assert_eq!(large, 8 * small);
}
