use iqleb_core::audio::AudioOptions;
use iqleb_core::{ConvertOptions, OutputFormat};

use super::support::{
    aiff_text, aiff_with, flac_blocks, info_chunk, names, parse_wav, raw_chunk, run, run_with,
    signal, vorbis_entries, wav, wav_with, Depth, RATE_44100,
};

fn tagged_wav(dir: &std::path::Path) -> std::path::PathBuf {
    let input = dir.join("tagged.wav");
    std::fs::write(
        &input,
        wav_with(
            44_100,
            2,
            Depth::S16,
            &[info_chunk(&[
                (b"INAM", "Blue"),
                (b"IART", "Someone"),
                (b"IPRD", "The Album"),
                (b"ITRK", "3/12"),
                (b"ICRD", "1999-05-01"),
                (b"IGNR", "Jazz"),
                (b"ICMT", "a note"),
            ])],
            &signal(Depth::S16, 2, 2_000),
        ),
    )
    .unwrap();
    input
}

#[test]
fn riff_info_fields_become_vorbis_comments() {
    let dir = tempfile::tempdir().unwrap();
    let flac = dir.path().join("a.flac");
    let report = run(&tagged_wav(dir.path()), &flac, OutputFormat::Flac).unwrap();
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    let blocks = flac_blocks(&std::fs::read(&flac).unwrap());
    let comment = blocks.iter().find(|(kind, _)| *kind == 4).unwrap();
    let mut entries = vorbis_entries(&comment.1);
    entries.sort();
    assert_eq!(
        entries,
        [
            "ALBUM=The Album",
            "ARTIST=Someone",
            "COMMENT=a note",
            "DATE=1999",
            "GENRE=Jazz",
            "TITLE=Blue",
            "TRACKNUMBER=3",
            "TRACKTOTAL=12",
        ]
    );
}

#[test]
fn tags_survive_wav_to_flac_to_wav() {
    let dir = tempfile::tempdir().unwrap();
    let (flac, back) = (dir.path().join("a.flac"), dir.path().join("b.wav"));
    run(&tagged_wav(dir.path()), &flac, OutputFormat::Flac).unwrap();
    let report = run(&flac, &back, OutputFormat::Wav).unwrap();
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    let bytes = std::fs::read(&back).unwrap();
    for needle in [
        "Blue",
        "Someone",
        "The Album",
        "3/12",
        "1999",
        "Jazz",
        "a note",
    ] {
        assert!(
            bytes
                .windows(needle.len())
                .any(|window| window == needle.as_bytes()),
            "{needle}"
        );
    }
}

#[test]
fn an_aiff_has_no_slot_for_album_track_year_or_genre_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let aiff = dir.path().join("a.aiff");
    let report = run(&tagged_wav(dir.path()), &aiff, OutputFormat::Aiff).unwrap();
    assert_eq!(report.notes.len(), 1);
    assert_eq!(
        report.notes[0],
        "4 tag fields cannot be stored in AIFF chunks and were left out: album, track, year, genre."
    );
    assert_eq!(report.note_details[0].kind.code(), "audioTagsDropped");
    assert_eq!(
        report.note_details[0].columns,
        ["album", "track", "year", "genre"]
    );
    let bytes = std::fs::read(&aiff).unwrap();
    for (id, text) in [(b"NAME", "Blue"), (b"AUTH", "Someone"), (b"ANNO", "a note")] {
        let at = bytes.windows(4).position(|window| window == id).unwrap();
        assert_eq!(&bytes[at + 8..at + 8 + text.len()], text.as_bytes());
    }
}

#[test]
fn aiff_text_chunks_become_riff_info() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.aiff");
    std::fs::write(
        &input,
        aiff_with(
            RATE_44100,
            1,
            100,
            16,
            None,
            &[
                aiff_text(b"NAME", "Odd"),
                aiff_text(b"AUTH", "Me"),
                aiff_text(b"ANNO", "first"),
                aiff_text(b"ANNO", "second"),
            ],
            &[0; 200],
        ),
    )
    .unwrap();
    let wav_out = dir.path().join("a.wav");
    let report = run(&input, &wav_out, OutputFormat::Wav).unwrap();
    assert!(report.notes.is_empty());
    let bytes = std::fs::read(&wav_out).unwrap();
    for needle in ["Odd", "Me", "first"] {
        assert!(
            bytes
                .windows(needle.len())
                .any(|window| window == needle.as_bytes()),
            "{needle}"
        );
    }
    assert!(!bytes.windows(6).any(|window| window == b"second"));
}

#[test]
fn a_broadcast_wave_description_is_read_as_the_comment() {
    let dir = tempfile::tempdir().unwrap();
    let mut bext = b"Scene 4 take 2".to_vec();
    bext.resize(602, 0);
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav_with(
            48_000,
            1,
            Depth::S24,
            &[raw_chunk(b"bext", &bext)],
            &signal(Depth::S24, 1, 100),
        ),
    )
    .unwrap();
    let flac = dir.path().join("a.flac");
    run(&input, &flac, OutputFormat::Flac).unwrap();
    let blocks = flac_blocks(&std::fs::read(&flac).unwrap());
    let comment = blocks.iter().find(|(kind, _)| *kind == 4).unwrap();
    assert_eq!(vorbis_entries(&comment.1), ["COMMENT=Scene 4 take 2"]);
}

#[test]
fn fail_on_loss_refuses_a_tag_drop_with_the_note_kind_and_publishes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = tagged_wav(dir.path());
    let aiff = dir.path().join("a.aiff");
    let options = ConvertOptions {
        to: OutputFormat::Aiff,
        fail_on_loss: true,
        ..ConvertOptions::default()
    };
    let error = run_with(&input, &aiff, &options).unwrap_err();
    assert_eq!(error.kind(), "fidelity-loss");
    assert!(error.to_string().contains("(audioTagsDropped)"), "{error}");
    assert!(!aiff.exists());
    assert_eq!(names(dir.path()), ["tagged.wav"]);
}

#[test]
fn a_requested_rate_and_channel_change_is_reported_and_loss_classified() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav(44_100, 2, Depth::S16, &signal(Depth::S16, 2, 44_100)),
    )
    .unwrap();
    let output = dir.path().join("b.wav");
    let aiff = dir.path().join("b.aiff");
    let options = ConvertOptions {
        to: OutputFormat::Aiff,
        audio: AudioOptions {
            sample_rate: Some(22_050),
            channels: Some(1),
            ..AudioOptions::default()
        },
        ..ConvertOptions::default()
    };
    let report = run_with(&input, &aiff, &options).unwrap();
    let kinds: Vec<_> = report
        .note_details
        .iter()
        .map(|detail| detail.kind.code())
        .collect();
    assert_eq!(kinds, ["audioResampled", "audioChannelsMixed"]);
    assert!(report
        .note_details
        .iter()
        .all(|detail| detail.kind.is_loss()));
    run(&aiff, &output, OutputFormat::Wav).unwrap();
    let parts = parse_wav(&std::fs::read(&output).unwrap());
    assert_eq!((parts.rate, parts.channels), (22_050, 1));
    assert_eq!(parts.data.len(), 22_050 * 2);

    let refused = run_with(
        &input,
        &dir.path().join("c.aiff"),
        &ConvertOptions {
            fail_on_loss: true,
            ..options
        },
    )
    .unwrap_err();
    assert_eq!(refused.kind(), "fidelity-loss");
    assert!(
        refused
            .to_string()
            .contains("(audioResampled, audioChannelsMixed)"),
        "{refused}"
    );
}

#[test]
fn mono_to_stereo_is_not_a_loss() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav(44_100, 1, Depth::S16, &signal(Depth::S16, 1, 500)),
    )
    .unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Aiff,
        fail_on_loss: true,
        audio: AudioOptions {
            channels: Some(2),
            ..AudioOptions::default()
        },
        ..ConvertOptions::default()
    };
    let report = run_with(&input, &dir.path().join("a.aiff"), &options).unwrap();
    assert_eq!(
        report.note_details[0].kind.code(),
        "audioChannelsDuplicated"
    );
    assert!(!report.note_details[0].kind.is_loss());
}
