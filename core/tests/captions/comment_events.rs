use iqleb_core::subtitle::{parse_ass, write_ass, write_vtt, AssVariant};

const TEXT: &str = r"{\k20}{a note}one\Ntwo\hthree {\an8\pos(1,2)}\{x\}";

fn file() -> String {
    format!(
        "[Events]\nFormat: Start, End, Text\nComment: 0:00:01.00,0:00:02.00,{TEXT}\nDialogue: 0:00:03.00,0:00:04.00,a\n"
    )
}

#[test]
fn a_comment_event_keeps_its_text_as_read_in_ass_and_ssa() {
    let captions = parse_ass(&file()).unwrap();
    for (variant, first) in [(AssVariant::Ass, "0"), (AssVariant::Ssa, "Marked=0")] {
        let written = write_ass(&captions, variant).unwrap();
        let line = format!("Comment: {first},0:00:01.00,0:00:02.00,Default,,0,0,0,,{TEXT}\n");
        assert!(written.contains(&line), "{written}");
        let again = write_ass(&parse_ass(&written).unwrap(), variant).unwrap();
        assert_eq!(again, written);
    }
}

#[test]
fn a_comment_event_becomes_a_note_without_its_override_blocks() {
    let written = write_vtt(&parse_ass(&file()).unwrap()).unwrap();
    assert!(
        written.contains("NOTE one\ntwo\u{a0}three {x}\n"),
        "{written}"
    );
    assert!(
        !written.contains("k20") && !written.contains("pos("),
        "{written}"
    );
}
