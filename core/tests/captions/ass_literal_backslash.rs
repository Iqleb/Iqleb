use iqleb_core::subtitle::{parse_ass, parse_srt, write_ass, write_srt, AssVariant};

fn srt(text: &str) -> String {
    format!("1\n00:00:01,000 --> 00:00:02,000\n{text}\n")
}

fn event(text: &str) -> String {
    let ass = write_ass(&parse_srt(&srt(text)).unwrap(), AssVariant::Ass).unwrap();
    let (_, event) = ass.rsplit_once("0,0,0,,").unwrap();
    event.trim_end_matches('\n').to_owned()
}

fn assert_survives(text: &str) {
    let captions = parse_srt(&srt(text)).unwrap();
    for variant in [AssVariant::Ass, AssVariant::Ssa] {
        let read = parse_ass(&write_ass(&captions, variant).unwrap()).unwrap();
        assert_eq!(read.cues, captions.cues, "{text:?}");
        assert_eq!(write_srt(&read).unwrap(), srt(text), "{text:?}");
    }
}

#[test]
fn a_backslash_before_a_letter_ass_gives_a_meaning_survives() {
    for text in ["C:\\New", "C:\\new", "C:\\home", "\\\\Nas\\n\\h"] {
        assert_survives(text);
    }
}

#[test]
fn a_backslash_before_a_brace_or_a_style_tag_survives() {
    for text in [
        "a\\}",
        "a\\{b\\}",
        "a\\<b>c</b>",
        "<i>a\\</i> b",
        "a\\\nN",
        "a\\",
    ] {
        assert_survives(text);
    }
}

#[test]
fn a_word_joiner_after_a_backslash_in_the_text_survives() {
    assert_survives("a\\\u{2060}N \\\u{2060} \u{2060}b");
}

#[test]
fn only_a_backslash_that_would_be_misread_gets_a_word_joiner() {
    assert_eq!(event("C:\\dir\\New"), "C:\\dir\\\u{2060}New");
    assert_eq!(event("one\ntwo"), "one\\Ntwo");
}

#[test]
fn a_word_joiner_after_a_backslash_is_not_text() {
    let ass = write_ass(&parse_srt(&srt("X")).unwrap(), AssVariant::Ass)
        .unwrap()
        .replace(",,X", ",,C:\\\u{2060}dir\\\u{2060}New\\Nend");
    assert_eq!(
        write_srt(&parse_ass(&ass).unwrap()).unwrap(),
        srt("C:\\dir\\New\nend")
    );
}
