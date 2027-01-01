use iqleb_core::subtitle::{parse_ttml, TimingIssue};

use super::support::text;

fn read(body: &str) -> (Vec<(u64, u64, String)>, u64) {
    let source = format!("<tt xmlns=\"http://www.w3.org/ns/ttml\"><body>{body}</body></tt>");
    let captions = parse_ttml(&source).unwrap();
    let cues = captions
        .cues
        .iter()
        .map(|cue| (cue.start, cue.end, text(&cue.spans)))
        .collect();
    let without_duration = captions
        .timing_issues()
        .into_iter()
        .find(|(issue, _)| *issue == TimingIssue::ZeroDuration)
        .map_or(0, |(_, count)| count);
    (cues, without_duration)
}

fn cue(start: u64, end: u64, words: &str) -> (u64, u64, String) {
    (start, end, words.to_owned())
}

#[test]
fn a_cue_ends_with_its_container() {
    let (cues, unshown) = read(concat!(
        "<div begin=\"10s\" end=\"15s\">",
        "<p begin=\"1s\" end=\"20s\">long</p>",
        "<p begin=\"2s\" dur=\"30s\">longer</p>",
        "<p begin=\"3s\">open</p></div>"
    ));
    assert_eq!(
        cues,
        [
            cue(11000, 15000, "long"),
            cue(12000, 15000, "longer"),
            cue(13000, 15000, "open")
        ]
    );
    assert_eq!(unshown, 0);
}

#[test]
fn an_inner_container_does_not_outlast_the_outer_one() {
    let (cues, _) =
        read("<div end=\"5s\"><div end=\"9s\"><p begin=\"1s\" end=\"8s\">a</p></div></div>");
    assert_eq!(cues, [cue(1000, 5000, "a")]);
}

#[test]
fn a_cue_that_starts_after_its_container_ends_keeps_its_text_and_has_no_duration() {
    let (cues, unshown) = read(concat!(
        "<div begin=\"10s\" end=\"15s\">",
        "<p begin=\"5s\" end=\"7s\">at the end</p>",
        "<p begin=\"7s\" end=\"9s\">after <span>the</span> end</p>",
        "<p begin=\"1s\" end=\"2s\">inside</p></div>"
    ));
    assert_eq!(
        cues,
        [
            cue(15000, 15000, "at the end"),
            cue(17000, 17000, "after the end"),
            cue(11000, 12000, "inside")
        ]
    );
    assert_eq!(unshown, 2);
}

#[test]
fn the_earlier_of_end_and_dur_applies() {
    let (cues, _) = read(concat!(
        "<div><p begin=\"1s\" end=\"10s\" dur=\"2s\">dur</p>",
        "<p begin=\"4s\" end=\"5s\" dur=\"9s\">end</p></div>"
    ));
    assert_eq!(cues, [cue(1000, 3000, "dur"), cue(4000, 5000, "end")]);
}
