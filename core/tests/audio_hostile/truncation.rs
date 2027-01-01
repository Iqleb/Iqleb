use super::support::*;

fn every_prefix_is_refused_until_the_file_is_whole(file: &[u8], extension: &str) {
    for to in targets(extension) {
        for cut in 0..file.len() {
            let outcome = convert_bytes(&file[..cut], extension, to);
            assert_refused(&outcome, extension);
        }
        assert!(convert_bytes(file, extension, to).result.is_ok());
    }
}

#[test]
fn a_wav_cut_at_any_length_is_refused_and_leaves_nothing() {
    every_prefix_is_refused_until_the_file_is_whole(&wav_file(1, 40), "wav");
}

#[test]
fn an_aiff_cut_at_any_length_is_refused_and_leaves_nothing() {
    every_prefix_is_refused_until_the_file_is_whole(&aiff_file(1, 40), "aiff");
}

#[test]
fn a_flac_cut_at_any_length_is_refused_and_leaves_nothing() {
    every_prefix_is_refused_until_the_file_is_whole(&flac_file(1, 300), "flac");
}

#[test]
fn a_multi_frame_flac_cut_between_frames_is_refused_not_shortened() {
    let file = flac_file(2, 20_000);
    let start = flac_audio_start(&file);
    for cut in (start..file.len()).step_by(997) {
        for to in targets("flac") {
            assert_refused(&convert_bytes(&file[..cut], "flac", to), "flac");
        }
    }
}
