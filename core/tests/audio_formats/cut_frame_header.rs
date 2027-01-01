use iqleb_core::OutputFormat;

use super::damaged_frames::damaged_frames_in;
use super::support::{mp3_fixture, run};

const MIDDLE_FRAME: usize = 4_596;

fn damaged_frames(bytes: &[u8]) -> u64 {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.mp3");
    std::fs::write(&input, bytes).unwrap();
    damaged_frames_in(&input)
}

#[test]
fn an_mp3_cut_inside_a_frame_header_gets_the_skipped_frame_note() {
    let whole = mp3_fixture("cbr_stereo.mp3");
    for kept in 1..4 {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("cut.mp3");
        std::fs::write(&input, &whole[..MIDDLE_FRAME + kept]).unwrap();
        let report = run(&input, &dir.path().join("out.wav"), OutputFormat::Wav).unwrap();
        let note = report
            .note_details
            .iter()
            .find(|detail| detail.kind.code() == "audioFramesSkipped")
            .unwrap_or_else(|| panic!("no note with {kept} bytes of the header"));
        assert_eq!(note.count, Some(1), "{kept}");
    }
}

#[test]
fn an_mp3_cut_between_two_frames_counts_no_damage() {
    assert_eq!(
        damaged_frames(&mp3_fixture("cbr_stereo.mp3")[..MIDDLE_FRAME]),
        0
    );
}

#[test]
fn zero_padding_shorter_than_a_frame_header_counts_no_damage() {
    for padding in 1..4 {
        let mut bytes = mp3_fixture("cbr_stereo.mp3")[..MIDDLE_FRAME].to_vec();
        bytes.resize(MIDDLE_FRAME + padding, 0);
        assert_eq!(damaged_frames(&bytes), 0, "{padding}");
    }
}

#[test]
fn a_tag_after_the_last_frame_counts_no_damage() {
    let mut old_tag = b"TAG".to_vec();
    old_tag.resize(128, b' ');
    let mut ape_tag = b"APETAGEX".to_vec();
    for word in [2_000_u32, 32, 0, 0, 0, 0] {
        ape_tag.extend(word.to_le_bytes());
    }
    for tag in [old_tag, ape_tag] {
        let bytes = [&mp3_fixture("cbr_stereo.mp3")[..MIDDLE_FRAME], &tag].concat();
        assert_eq!(damaged_frames(&bytes), 0);
    }
}
