use crate::common::{run_args, stdout_of};

#[test]
fn the_audio_help_names_every_option_that_allows_flac_and_every_target_that_refuses() {
    let help = stdout_of(&run_args(&["convert", "--help"]));
    let words = help.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        words.contains(
            "FLAC to FLAC is converted only when this, --sample-rate or --channels is given."
        ),
        "{words}"
    );
    let refusing = "WAV, AIFF, FLAC, M4A, CAF and AU have none and refuse it.";
    assert_eq!(words.matches(refusing).count(), 2, "{words}");
}
