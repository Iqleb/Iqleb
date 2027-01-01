use iqleb_core::subtitle::{parse_srt, parse_vtt, write_srt, write_vtt};

fn one_cue(text: &str) -> String {
    format!("WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n{text}\n")
}

#[test]
fn a_text_line_like_a_timing_line_stays_in_its_cue() {
    for text in [
        "hello\n00:00:07,000 --&gt; 00:00:08,000\nworld",
        "00:00:07,000 --&gt; 00:00:08,000",
        "5\n00:00:07.000 --&gt; 00:00:08.000 X1:2",
        "00:00:07,000 --&gt; 00:00:08,000\n00:00:09,000 --&gt; 00:00:10,000",
        "a --&gt; b\n00:00:07,000 --&gt; 00:00:08,000",
    ] {
        let vtt = one_cue(text);
        let srt = write_srt(&parse_vtt(&vtt).unwrap()).unwrap();
        let again = parse_srt(&srt).unwrap();
        assert_eq!(again.cues.len(), 1, "{srt}");
        assert_eq!(write_srt(&again).unwrap(), srt);
        assert_eq!(write_vtt(&again).unwrap(), vtt);
        assert!(again.constructs().is_empty());
    }
}

#[test]
fn the_tag_before_such_a_line_is_one_the_cue_does_not_use() {
    for (open, tag) in [("<i>", "b"), ("<i><b>", "u")] {
        let vtt = one_cue(&format!("{open}a\n00:00:07,000 --&gt; 00:00:08,000"));
        let srt = write_srt(&parse_vtt(&vtt).unwrap()).unwrap();
        let line = format!("\n<{tag}></{tag}>00:00:07,000 --> 00:00:08,000\n");
        assert!(srt.ends_with(&line), "{srt}");
        assert_eq!(write_srt(&parse_srt(&srt).unwrap()).unwrap(), srt);
        let read = parse_srt(&srt).unwrap();
        assert_eq!(read.constructs().len(), open.matches('<').count());
    }
}

#[test]
fn a_carriage_return_before_such_a_line_is_a_line_break() {
    for breaks in ["&#13;", "&#13;&#13;"] {
        let vtt = one_cue(&format!("hello{breaks}00:00:07,000 --&gt; 00:00:08,000"));
        let srt = write_srt(&parse_vtt(&vtt).unwrap()).unwrap();
        assert_eq!(parse_srt(&srt).unwrap().cues.len(), 1, "{srt}");
    }
}

#[test]
fn an_empty_tag_pair_elsewhere_is_read_as_before() {
    for text in ["<i></i>a", "a <i></i>00:00:07,000 --> 00:00:08,000"] {
        let srt = format!("1\n00:00:01,000 --> 00:00:02,000\n{text}\n");
        let captions = parse_srt(&srt).unwrap();
        assert_eq!(captions.constructs().len(), 1);
        assert_eq!(write_srt(&captions).unwrap(), srt);
    }
}

#[test]
fn other_lines_with_an_arrow_are_written_as_they_are() {
    for line in [
        "a --&gt; b",
        "00:00:07,000 --&gt; 00:00:08,000 then",
        "at 00:00:07,000 --&gt; 00:00:08,000",
    ] {
        let srt = write_srt(&parse_vtt(&one_cue(line)).unwrap()).unwrap();
        assert!(!srt.contains('<'), "{srt}");
        assert_eq!(parse_srt(&srt).unwrap().cues.len(), 1);
    }
}
