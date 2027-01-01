use iqleb_core::subtitle::parse_ttml;

use super::support::fixture_text;

const CUE: &str = "<tt><head><metadata><x/></metadata></head><body><div><p begin=\"1s\" end=\"2s\">a <span>b</span></p><p>c</p></div></body></tt>";

#[test]
fn a_file_that_ends_at_any_place_before_its_last_tag_is_refused() {
    for whole in [CUE.to_owned(), fixture_text("streaming.ttml")] {
        let end = whole.trim_end().len();
        for cut in (0..end).filter(|cut| whole.is_char_boundary(*cut)) {
            assert!(
                parse_ttml(&whole[..cut]).is_err(),
                "{:?} was read",
                &whole[..cut]
            );
        }
        assert_eq!(parse_ttml(&whole[..end]), parse_ttml(&whole));
        assert!(!parse_ttml(&whole).unwrap().cues.is_empty());
    }
}

#[test]
fn a_file_that_ends_between_two_tags_is_said_to_end_early() {
    for tag in [
        "<metadata>",
        "<div>",
        "a <span>",
        "</p>",
        "</div>",
        "</body>",
    ] {
        let cut = CUE.find(tag).unwrap() + tag.len();
        let error = parse_ttml(&CUE[..cut]).unwrap_err().to_string();
        assert!(
            error.contains("the file ends early"),
            "after {tag}: {error}"
        );
    }
}

#[test]
fn what_may_follow_the_last_tag_is_accepted() {
    for end in ["\n", "<!-- end -->", "<?end?>\n"] {
        assert_eq!(
            parse_ttml(&format!("{CUE}{end}")),
            parse_ttml(CUE),
            "{end:?}"
        );
    }
    assert!(parse_ttml("<tt/>").unwrap().cues.is_empty());
}
