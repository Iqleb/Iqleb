use iqleb_formats::{InputFormat, OutputFormat};
use iqleb_shell_ext::menu::every_input_allows;

#[test]
fn no_input_offers_microdvd_which_needs_a_frame_rate() {
    for input in [InputFormat::Srt, InputFormat::Vtt, InputFormat::Sbv] {
        assert!(!every_input_allows(&[input], OutputFormat::MicroDvd));
        assert!(every_input_allows(&[input], OutputFormat::Ass));
    }
    assert!(every_input_allows(
        &[InputFormat::MicroDvd],
        OutputFormat::Srt
    ));
}
