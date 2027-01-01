use super::support::*;

fn listed(parameters: &str) -> (String, Vec<String>) {
    let document = eml(message(
        "Content-Type: multipart/mixed; boundary=m\n",
        &format!(
            "--m\n\nbody\n--m\nContent-Type: application/pdf\nContent-Disposition: attachment; {parameters}\n\nx\n--m--\n"
        ),
    ));
    let line = paragraph_texts(&document).pop().expect("an attachment");
    let name = line.split(" — ").next().expect("a name").to_owned();
    (name, reasons(&document))
}

#[test]
fn a_named_text_that_is_the_whole_message_is_shown() {
    for kind in ["plain", "html"] {
        let document = eml(message(
            &format!("Content-Type: text/{kind}; charset=utf-8; name=\"note.txt\"\n"),
            "The whole body\n",
        ));
        assert_eq!(paragraph_texts(&document)[2..], ["The whole body"]);
        assert!(reasons(&document).is_empty(), "{kind}");
    }
}

#[test]
fn a_named_text_inside_a_multipart_stays_an_attachment() {
    let document = eml(message(
        "Content-Type: multipart/mixed; boundary=m\n",
        "--m\nContent-Type: text/plain; name=note.txt\n\nnoted\n--m--\n",
    ));
    assert_eq!(
        paragraph_texts(&document)[2..],
        ["Attachments (1)", "note.txt — text/plain — 5 B"]
    );
}

#[test]
fn a_whole_message_with_an_attachment_disposition_stays_an_attachment() {
    for disposition in ["attachment", "attachment; filename=note.txt", "x-other"] {
        let document = eml(message(
            &format!(
                "Content-Type: text/plain; name=note.txt\nContent-Disposition: {disposition}\n"
            ),
            "noted\n",
        ));
        assert!(
            all_text(&document).contains("note.txt — text/plain — 6 B"),
            "{disposition}"
        );
    }
}

#[test]
fn the_extended_name_wins_in_either_order() {
    for parameters in [
        "filename*=utf-8''%C3%A9.pdf; filename=\"e.pdf\"",
        "filename=\"e.pdf\"; filename*=utf-8''%C3%A9.pdf",
        "filename=\"e.pdf\"; filename*0*=utf-8''%C3%A9; filename*1=.pdf",
    ] {
        assert_eq!(
            listed(parameters),
            (
                "é.pdf".to_owned(),
                vec!["mail-attachments-listed".to_owned()]
            ),
            "{parameters}"
        );
    }
}

#[test]
fn the_plain_name_is_kept_when_the_extended_one_cannot_be_read() {
    for parameters in [
        "filename*=x-unknown''%C3.pdf; filename=\"e.pdf\"",
        "filename=\"e.pdf\"; filename*=x-unknown''%C3.pdf",
        "filename*=utf-8''; filename=e.pdf",
        "filename*=utf-8''%20; filename=e.pdf",
        "filename=e.pdf; filename*1=.exe",
        "filename=e.pdf; filename*0=a; filename*2=.exe",
    ] {
        assert_eq!(
            listed(parameters),
            (
                "e.pdf".to_owned(),
                vec!["mail-attachments-listed".to_owned()]
            ),
            "{parameters}"
        );
    }
}

#[test]
fn the_extended_name_is_kept_when_neither_can_be_read() {
    let (name, reasons) = listed("filename*=x-unknown''a%C3; filename=\"=?x-other?Q?b=C3?=\"");
    assert_eq!(name, "a\u{FFFD}");
    assert!(reasons.contains(&"mail-charset-unsupported".to_owned()));
}

#[test]
fn an_extended_name_without_its_first_piece_is_listed_when_it_is_the_only_name() {
    assert_eq!(listed("filename*1=.exe").0, ".exe");
}

#[test]
fn the_first_of_two_plain_names_is_listed() {
    assert_eq!(listed("filename=a.pdf; filename=b.pdf").0, "a.pdf");
}
