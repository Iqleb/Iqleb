use super::support::*;
use iqleb_core::rich_content::DocumentBlock;

fn attachment_name(parameters: &str) -> String {
    let bytes = message(
        "Content-Type: multipart/mixed; boundary=m\n",
        &format!(
            "--m\nContent-Type: text/plain\n\nbody\n--m\nContent-Type: application/octet-stream\nContent-Disposition: attachment; {parameters}\n\nABC\n--m--\n"
        ),
    );
    let document = eml(bytes);
    let line = blocks(&document)
        .iter()
        .find_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) if paragraph.list.is_some() => {
                Some(text(paragraph))
            }
            _ => None,
        })
        .expect("an attachment line");
    line.split(" — ").next().expect("a name").to_owned()
}

fn fillers(count: usize) -> String {
    (0..count)
        .map(|index| format!("p{index}=x; "))
        .collect::<String>()
}

#[test]
fn a_backslash_outside_quotes_does_not_escape_a_quote() {
    assert_eq!(attachment_name("filename=a\\\"b; size=1"), "a\\\"b; size=1");
}

#[test]
fn text_after_the_closing_quote_of_a_parameter_is_dropped() {
    assert_eq!(attachment_name("filename=\"a\"b"), "a");
}

#[test]
fn the_hundred_and_twenty_eighth_parameter_is_read() {
    assert_eq!(
        attachment_name(&format!("{}filename=real.txt", fillers(127))),
        "real.txt"
    );
}

#[test]
fn the_hundred_and_twenty_ninth_parameter_is_ignored() {
    assert_eq!(
        attachment_name(&format!("{}filename=real.txt", fillers(128))),
        "(unnamed)"
    );
}

#[test]
fn a_hundred_and_twenty_eight_continuation_pieces_are_all_joined() {
    let pieces = (0..128)
        .map(|index| format!("filename*{index}=a"))
        .collect::<Vec<_>>()
        .join("; ");
    assert_eq!(attachment_name(&pieces), "a".repeat(128));
}

#[test]
fn continuation_pieces_are_joined_in_index_order() {
    assert_eq!(attachment_name("filename*1=b.txt; filename*0=a"), "ab.txt");
}

#[test]
fn only_the_first_continuation_piece_carries_a_charset_and_language() {
    assert_eq!(
        attachment_name("filename*0*=utf-8''a; filename*1*=b'c'd.txt"),
        "ab'c'd.txt"
    );
}

#[test]
fn an_empty_charset_in_an_extended_value_defaults_to_utf_8() {
    assert_eq!(attachment_name("filename*=''caf%C3%A9.txt"), "café.txt");
}

#[test]
fn a_continuation_piece_without_an_asterisk_is_not_percent_decoded() {
    assert_eq!(
        attachment_name("filename*0*=utf-8''a%41; filename*1=b%41.txt"),
        "aAb%41.txt"
    );
}
