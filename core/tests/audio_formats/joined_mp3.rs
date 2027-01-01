use iqleb_core::audio::{open_mp3, PcmDecoder};
use iqleb_core::OutputFormat;

use super::support::{mp3_fixture, parse_wav, run};

const SONG: usize = 22_050;

struct Decoded {
    samples: Vec<u8>,
    damaged: u64,
    declared: Option<u64>,
}

impl Decoded {
    fn frames(&self) -> usize {
        self.samples.len() / 8
    }
}

fn decoded(parts: &[&[u8]]) -> Decoded {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("joined.mp3");
    std::fs::write(&input, parts.concat()).unwrap();
    let mut decoder = open_mp3(&input).unwrap();
    let declared = decoder.info().total_frames;
    let mut samples = Vec::new();
    while let Some(chunk) = decoder.next_chunk(4096).unwrap() {
        samples.extend_from_slice(chunk.bytes());
    }
    Decoded {
        samples,
        damaged: decoder.damaged_frames(),
        declared,
    }
}

#[test]
fn joined_songs_are_all_decoded_and_each_is_trimmed_to_its_own_length() {
    let (one, two) = (mp3_fixture("cbr_stereo.mp3"), mp3_fixture("vbr_tagged.mp3"));
    let (alone_one, alone_two) = (decoded(&[&one]).samples, decoded(&[&two]).samples);

    let two_songs = decoded(&[&one, &two]);
    assert_eq!(two_songs.frames(), 2 * SONG);
    assert!(two_songs.samples == [&alone_one[..], &alone_two].concat());
    assert_eq!((two_songs.damaged, two_songs.declared), (0, None));

    let three_songs = decoded(&[&one, &two, &one]);
    assert!(three_songs.samples == [&alone_one[..], &alone_two, &alone_one].concat());
    assert_eq!(three_songs.damaged, 0);
}

#[test]
fn a_frame_the_first_header_did_not_count_does_not_hide_the_next_song() {
    let mut short = mp3_fixture("cbr_stereo.mp3");
    let at = short.windows(4).position(|tag| tag == b"Info").unwrap();
    let count = u32::from_be_bytes(short[at + 8..at + 12].try_into().unwrap());
    short[at + 8..at + 12].copy_from_slice(&(count - 1).to_be_bytes());

    let joined = decoded(&[&short, &mp3_fixture("vbr_tagged.mp3")]);

    assert_eq!(joined.frames(), 2 * SONG - 1152);
    assert_eq!(joined.damaged, 0);
}

#[test]
fn a_joined_song_without_a_length_header_is_decoded_to_its_end() {
    let (one, two) = (mp3_fixture("cbr_stereo.mp3"), mp3_fixture("no_xing.mp3"));
    let joined = decoded(&[&one, &two]);
    assert_eq!(joined.frames(), SONG + 21 * 1152);
    assert!(joined.samples == [decoded(&[&one]).samples, decoded(&[&two]).samples].concat());
    assert_eq!(joined.damaged, 0);
}

#[test]
fn a_last_song_that_fills_the_file_ends_at_its_own_count() {
    let mut short = mp3_fixture("cbr_stereo.mp3");
    let at = short.windows(4).position(|tag| tag == b"Info").unwrap();
    short[at + 8..at + 12].copy_from_slice(&10_u32.to_be_bytes());
    let alone = decoded(&[&short]).samples;
    let one = mp3_fixture("vbr_tagged.mp3");

    let joined = decoded(&[&one, &short]);

    assert!(alone.len() < SONG * 8);
    assert!(joined.samples == [decoded(&[&one]).samples, alone].concat());
}

#[test]
fn audio_that_cannot_be_decoded_after_a_song_is_counted_and_the_next_song_is_read() {
    let one = mp3_fixture("cbr_stereo.mp3");
    let layer_two = mp3_fixture("layer2.mp3");
    let mut free_format = vec![0; 2000];
    free_format[..4].copy_from_slice(&[0xFF, 0xFB, 0x00, 0x00]);
    let tagged = [
        b"ID3\x04\0\0\0\0\0\x04\xFF\xFB\x90\0".as_slice(),
        &layer_two,
    ]
    .concat();

    let mut tags = b"TAG".to_vec();
    tags.resize(128, b' ');
    tags.extend_from_slice(b"ID3\x04\0\x10\0\0\0\x02\0\x003DI\x04\0\x10\0\0\0\x02".as_slice());
    let twice_tagged = [&tags[..], &layer_two].concat();

    for foreign in [&layer_two, &free_format, &tagged, &twice_tagged] {
        let last = decoded(&[&one, foreign]);
        assert_eq!((last.frames(), last.damaged), (SONG, 1));

        let between = decoded(&[&one, foreign, &mp3_fixture("vbr_tagged.mp3")]);
        assert_eq!((between.frames(), between.damaged), (2 * SONG, 1));
    }
}

#[test]
fn a_joined_song_of_another_rate_is_left_out_with_the_loss_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("joined.mp3");
    let parts = [
        mp3_fixture("cbr_stereo.mp3"),
        mp3_fixture("mono_22k.mp3"),
        mp3_fixture("vbr_tagged.mp3"),
    ];
    std::fs::write(&input, parts.concat()).unwrap();
    let wav = dir.path().join("out.wav");

    let report = run(&input, &wav, OutputFormat::Wav).unwrap();

    let skipped = report
        .note_details
        .iter()
        .find(|detail| detail.kind.code() == "audioFramesSkipped")
        .and_then(|detail| detail.count)
        .unwrap();
    assert!(skipped >= 11_025 / 576, "{skipped}");
    let parts = parse_wav(&std::fs::read(&wav).unwrap());
    assert_eq!(parts.data.len(), 2 * SONG * 8);
}

#[test]
fn songs_whose_header_leaves_no_audio_do_not_hide_what_follows() {
    let mut empty = mp3_fixture("cbr_stereo.mp3");
    let at = empty.windows(4).position(|tag| tag == b"Info").unwrap();
    empty[at + 8..at + 12].copy_from_slice(&0_u32.to_be_bytes());
    empty[at + 12..at + 16].copy_from_slice(&0_u32.to_be_bytes());

    let joined = decoded(&[&empty, &mp3_fixture("vbr_tagged.mp3")]);

    assert!(joined.frames() >= 2 * SONG);
}

#[test]
fn a_single_song_keeps_its_declared_length_whatever_follows_its_audio() {
    let song = mp3_fixture("cbr_stereo.mp3");
    let mut old_tag = b"TAG".to_vec();
    old_tag.resize(128, b' ');
    let start = song
        .windows(2)
        .position(|pair| pair == [0xFF, 0xFB])
        .unwrap();
    let one_frame = song[start..start + 417 + usize::from(song[start + 2] >> 1 & 1)].to_vec();
    for tail in [
        vec![],
        vec![0; 4096],
        old_tag,
        song[..200].to_vec(),
        one_frame,
    ] {
        let alone = decoded(&[&song, &tail]);
        assert_eq!(alone.frames(), SONG);
        assert_eq!((alone.damaged, alone.declared), (0, Some(SONG as u64)));
    }
}

#[test]
fn a_song_that_stops_mid_sound_leaves_nothing_in_the_next_one() {
    const TEN_FRAMES_AND_HEADER: usize = 4596;
    let mut cut = mp3_fixture("cbr_stereo.mp3");
    cut.truncate(TEN_FRAMES_AND_HEADER);
    let at = cut.windows(4).position(|tag| tag == b"Info").unwrap();
    cut[at + 8..at + 12].copy_from_slice(&10_u32.to_be_bytes());
    let next = mp3_fixture("no_xing.mp3");

    let joined = decoded(&[&cut, &next]);

    assert!(joined.samples == [decoded(&[&cut]).samples, decoded(&[&next]).samples].concat());
    assert_eq!(joined.damaged, 0);
}

#[test]
fn every_tagged_song_of_another_rate_is_counted() {
    let mut other = b"ID3\x04\0\0\0\0\0\x04song".to_vec();
    other.extend(mp3_fixture("mono_22k.mp3"));
    let one = mp3_fixture("cbr_stereo.mp3");

    let single = decoded(&[&one, &other]);
    let twice = decoded(&[&one, &other, &other]);

    assert!(single.damaged > 1);
    assert_eq!((twice.frames(), twice.damaged), (SONG, 2 * single.damaged));
}
