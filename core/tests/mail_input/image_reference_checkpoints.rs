use std::cell::Cell;

use iqleb_core::rich_content::{read_mail_bytes, MailKind};

use super::support::message;

const PNG: &str = "iVBORw0KGgoAAAABJRU5ErkJggg==";

fn polls_for(references: usize) -> usize {
    let html = "<img src=\"cid:big\">".repeat(references);
    let bytes = message(
        "Content-Type: multipart/related; boundary=b\n",
        &format!(
            "--b\nContent-Type: text/html\n\n{html}\n--b\nContent-Type: image/png\nContent-ID: <big>\nContent-Transfer-Encoding: base64\n\n{PNG}\n--b--\n"
        ),
    );
    let polls = Cell::new(0);
    read_mail_bytes(&bytes, MailKind::Eml, &|| {
        polls.set(polls.get() + 1);
        false
    })
    .expect("EML reads");
    polls.get()
}

#[test]
fn the_256th_embedded_reference_polls_for_cancellation() {
    assert_eq!(polls_for(256), polls_for(255) + 1);
}

#[test]
fn the_512th_embedded_reference_polls_for_cancellation_again() {
    assert_eq!(polls_for(512), polls_for(511) + 1);
}
