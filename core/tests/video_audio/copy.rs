use iqleb_core::OutputFormat;

use super::support::*;

fn payload(packets: &[iqleb_core::video::Packet]) -> Vec<u8> {
    packets.iter().flat_map(|p| p.data.clone()).collect()
}

#[test]
fn aac_is_copied_into_m4a_packet_for_packet() {
    let done = extract("mp4-h264-aac.mp4", OutputFormat::M4a);
    done.result.unwrap();
    let source = audio_packets(&fixture("mp4-h264-aac.mp4"), None);
    let copied = audio_packets(&done.output, None);
    assert_eq!(source.len(), copied.len());
    assert_eq!(payload(&source), payload(&copied));
}

#[test]
fn alac_is_copied_into_m4a_packet_for_packet() {
    let done = extract("mov-mpeg4-alac.mov", OutputFormat::M4a);
    done.result.unwrap();
    let source = audio_packets(&fixture("mov-mpeg4-alac.mov"), None);
    let copied = audio_packets(&done.output, None);
    assert_eq!(payload(&source), payload(&copied));
}

#[test]
fn flac_is_copied_into_flac_with_its_frames_unchanged() {
    let done = extract("mkv-h264-flac.mkv", OutputFormat::Flac);
    done.result.unwrap();
    let source = payload(&audio_packets(&fixture("mkv-h264-flac.mkv"), None));
    let bytes = std::fs::read(&done.output).unwrap();
    assert!(bytes.starts_with(b"fLaC"));
    assert!(bytes.ends_with(&source));
}

#[test]
fn the_chosen_track_is_the_one_copied() {
    let name = "mkv-h264-two-aac-subtitle.mkv";
    let tracks = audio_streams(name);
    assert!(tracks.len() >= 2);
    let done = extract_stream(name, OutputFormat::M4a, Some(tracks[1]));
    done.result.unwrap();
    let wanted = audio_packets(&fixture(name), Some(tracks[1]));
    let copied = audio_packets(&done.output, None);
    assert_eq!(payload(&wanted), payload(&copied));
}

#[test]
fn a_copy_leaves_no_staging_file_behind() {
    let done = extract("mp4-h264-aac.mp4", OutputFormat::M4a);
    done.result.unwrap();
    assert_eq!(std::fs::read_dir(done.dir.path()).unwrap().count(), 1);
}

#[test]
fn the_report_says_the_audio_was_copied() {
    let report = extract("mp4-h264-aac.mp4", OutputFormat::M4a)
        .result
        .unwrap();
    assert!(
        report.notes[0].contains("copied into M4A"),
        "{:?}",
        report.notes
    );
    assert_eq!(report.note_details[0].key.as_deref(), Some("AAC"));
}
