use super::support::*;

fn esds(indication: u8, specific: &[u8]) -> Vec<u8> {
    esds_with(indication, specific, &[0])
}

fn esds_with(indication: u8, specific: &[u8], flags: &[u8]) -> Vec<u8> {
    let mut decoder = vec![indication, 0x15, 0, 0, 0];
    decoder.extend([0; 8]);
    decoder.extend([0x05, specific.len() as u8]);
    decoder.extend(specific);
    let mut stream = vec![0, 1];
    stream.extend(flags);
    stream.extend([0x04, decoder.len() as u8]);
    stream.extend(decoder);
    let mut body = vec![0x03, stream.len() as u8];
    body.extend(stream);
    full(b"esds", 0, &body)
}

fn refusal_text(file: &M4a) -> String {
    let error = decode_bytes(&file.build()).unwrap_err();
    assert_eq!(error.kind(), "read-failed", "{error}");
    error.to_string()
}

fn with_entry(entry: impl Fn(&Alac) -> Vec<u8>) -> M4a {
    let (alac, frames) = stereo(300);
    let mut file = M4a::new(alac, &frames);
    file.entry = entry(&alac);
    file
}

#[test]
fn every_aac_profile_is_refused_by_name() {
    for (specific, name) in [
        (vec![0x12, 0x10], "AAC-LC audio"),
        (vec![0x2B, 0x92], "HE-AAC audio"),
        (vec![0xEB, 0x92], "HE-AAC v2 audio"),
        (vec![0xBA, 0x10], "AAC-LD audio"),
        (vec![0xF8, 0xE0], "AAC-ELD audio"),
        (vec![0x0A, 0x10], "AAC Main audio"),
    ] {
        let file = with_entry(|alac| audio_entry(b"mp4a", alac, 0, &esds(0x40, &specific)));
        let text = refusal_text(&file);
        assert!(
            text.contains(name) && text.contains("patent pool"),
            "{name}: {text}"
        );
    }
}

#[test]
fn mp3_and_unknown_codecs_in_an_mp4_container_are_refused_by_name() {
    let file = with_entry(|alac| audio_entry(b"mp4a", alac, 0, &esds(0x6B, &[])));
    assert!(refusal_text(&file).contains("MP3 audio in an MP4 container"));
    let file = with_entry(|alac| audio_entry(b"mp4a", alac, 0, &[]));
    assert!(refusal_text(&file).contains("AAC audio"));
    let file = with_entry(|alac| audio_entry(b"Opus", alac, 0, &[]));
    assert!(refusal_text(&file).contains("'Opus' audio in an MP4 container"));
    let file = with_entry(|alac| audio_entry(b"enca", alac, 0, &[]));
    assert!(refusal_text(&file).contains("encrypted"));
}

#[test]
fn files_beyond_a_single_audio_track_are_refused() {
    let (alac, frames) = stereo(300);
    let mut file = M4a::new(alac, &frames);
    file.extra_traks = vec![video_trak()];
    assert!(refusal_text(&file).contains("video track"));
    let mut file = M4a::new(alac, &frames);
    file.extra_traks = vec![boxed(b"trak", &boxed(b"mdia", &hdlr(b"soun")))];
    assert!(refusal_text(&file).contains("2 sound tracks"));
}

#[test]
fn container_features_iqleb_does_not_read_are_refused_by_name() {
    let (alac, frames) = stereo(300);
    let mut file = M4a::new(alac, &frames);
    file.top_extra = vec![boxed(b"moof", &[])];
    assert!(refusal_text(&file).contains("fragmented MP4"));

    let mut file = M4a::new(alac, &frames);
    file.stbl_extra = vec![full(b"stz2", 0, &[0; 8])];
    assert!(refusal_text(&file).contains("stz2"));

    let mut file = M4a::new(alac, &frames);
    file.movie_timescale = 44_100;
    file.edits = Some((0, vec![(100, 0), (100, 200)]));
    assert!(refusal_text(&file).contains("edit list with 2 segments"));

    let mut file = M4a::new(alac, &frames);
    file.movie_timescale = 44_100;
    file.edits = Some((0, vec![(100, -1), (200, 0)]));
    assert!(refusal_text(&file).contains("delays the start"));
}

#[test]
fn alac_configurations_outside_the_format_are_refused() {
    for (edit, expected) in [
        (
            (|cookie: &mut Vec<u8>| cookie[5] = 8) as fn(&mut Vec<u8>),
            "8-bit ALAC",
        ),
        (|cookie: &mut Vec<u8>| cookie[4] = 1, "ALAC version 1"),
        (|cookie: &mut Vec<u8>| cookie[9] = 9, "9 channels"),
        (
            |cookie: &mut Vec<u8>| cookie[..4].copy_from_slice(&0_u32.to_be_bytes()),
            "0 samples per packet",
        ),
        (
            |cookie: &mut Vec<u8>| cookie[..4].copy_from_slice(&(1_u32 << 17).to_be_bytes()),
            "samples per packet",
        ),
        (|cookie: &mut Vec<u8>| cookie[8] = 0, "rice limit"),
        (|cookie: &mut Vec<u8>| cookie.truncate(20), "header ends"),
    ] {
        let file = with_entry(|alac| {
            let mut cookie = alac.cookie();
            edit(&mut cookie);
            audio_entry(b"alac", alac, 0, &full(b"alac", 0, &cookie))
        });
        let text = refusal_text(&file);
        assert!(text.contains(expected), "{expected}: {text}");
    }
}

#[test]
fn optional_stream_descriptor_fields_do_not_hide_the_profile() {
    let flags = [0xE0, 0, 7, 3, b'u', b'r', b'l', 0, 9];
    let file =
        with_entry(|alac| audio_entry(b"mp4a", alac, 0, &esds_with(0x40, &[0x2B, 0x92], &flags)));
    assert!(refusal_text(&file).contains("HE-AAC audio"));
}

#[test]
fn an_edit_list_declaring_more_entries_than_it_holds_is_refused() {
    let (alac, frames) = stereo(300);
    let mut file = M4a::new(alac, &frames);
    file.edits = Some((0, vec![(100, 0)]));
    let mut bytes = file.build();
    let at = position_of(&bytes, b"elst") + 8;
    bytes[at..at + 4].copy_from_slice(&1_000_u32.to_be_bytes());
    let error = decode_bytes(&bytes).unwrap_err();
    assert_eq!(error.kind(), "read-failed", "{error}");
    assert!(error
        .to_string()
        .contains("the edit list declares more entries than it holds"));
}
