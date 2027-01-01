use crate::common::options::options_for;
use iqleb_core::subtitle::{parse_sbv, parse_ttml, write_sbv, write_ttml, CaptionError, Captions};
use iqleb_core::{convert, OutputFormat};

use crate::common::write_file;

#[test]
fn a_microdvd_time_saturated_by_a_tiny_frame_rate_is_not_written_as_sbv_or_ttml() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "slow.sub",
        "{1}{1}0.0000001\n{9999999999}{9999999999}Hello\n",
    );
    for to in [OutputFormat::Sbv, OutputFormat::Ttml] {
        let output = input.with_extension(to.extension());
        let options = options_for(to);
        let error = convert(&input, &output, &options, |_| {}).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("beyond 999999999:59:59.999, the latest SBV and TTML time"),
            "{error}"
        );
        assert!(!output.exists());
    }
}

#[test]
fn sbv_and_ttml_write_the_latest_readable_time_and_refuse_one_millisecond_more() {
    type Write = fn(&Captions) -> Result<String, CaptionError>;
    type Parse = fn(&str) -> Result<Captions, CaptionError>;
    let formats: [(&'static str, Write, Parse); 2] = [
        ("SBV", write_sbv, parse_sbv),
        ("TTML", write_ttml, parse_ttml),
    ];
    let widest = "999999999:59:59.999";
    for (target, write, parse) in formats {
        let captions = parse_sbv(&format!("{widest},{widest}\nHello\n")).unwrap();
        let written = write(&captions).unwrap();
        assert_eq!(parse(&written).unwrap().cues, captions.cues, "{target}");
        for past_end in [false, true] {
            let mut past = captions.clone();
            let cue = &mut past.cues[0];
            *if past_end {
                &mut cue.end
            } else {
                &mut cue.start
            } += 1;
            assert_eq!(
                write(&past).unwrap_err(),
                CaptionError::BeyondClockRange {
                    cue: 1,
                    at: "1000000000:00:00.000".into(),
                }
            );
        }
    }
}
