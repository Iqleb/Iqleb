use iqleb_core::{inspect, Family, InputFormat, OutputFormat};

use super::support::{
    aiff_text, aiff_with, info_chunk, run, signal, wav, wav_with, Depth, RATE_44100,
};

#[test]
fn inspecting_a_wav_reports_the_declared_stream_without_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(
        &input,
        wav_with(
            48_000,
            2,
            Depth::S24,
            &[info_chunk(&[(b"INAM", "Song"), (b"IART", "Band")])],
            &signal(Depth::S24, 2, 96_000),
        ),
    )
    .unwrap();
    let info = inspect(&input, None).unwrap();
    assert_eq!(info.format, InputFormat::Wav);
    assert_eq!(info.family, Family::Audio);
    let audio = info.audio.unwrap();
    assert_eq!(audio.container, "WAV");
    assert_eq!(audio.codec, "PCM");
    assert!(!audio.lossy);
    assert_eq!(audio.duration_seconds, Some(2.0));
    assert_eq!(
        (audio.sample_rate, audio.channels, audio.bit_depth),
        (48_000, 2, Some(24))
    );
    assert_eq!(audio.bitrate_bps, Some(48_000 * 2 * 24));
    assert_eq!(audio.tag_count, 2);
    assert!(info.columns.is_empty() && info.image.is_none() && info.document.is_none());
}

#[test]
fn inspecting_aiff_and_flac_reports_container_and_codec() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.aiff");
    std::fs::write(
        &input,
        aiff_with(
            RATE_44100,
            1,
            44_100,
            16,
            None,
            &[aiff_text(b"NAME", "Title")],
            &vec![0; 88_200],
        ),
    )
    .unwrap();
    let audio = inspect(&input, None).unwrap().audio.unwrap();
    assert_eq!(
        (audio.container.as_str(), audio.codec.as_str()),
        ("AIFF", "PCM")
    );
    assert_eq!(audio.duration_seconds, Some(1.0));
    assert_eq!(audio.tag_count, 1);

    let flac = dir.path().join("a.flac");
    run(&input, &flac, OutputFormat::Flac).unwrap();
    let audio = inspect(&flac, None).unwrap().audio.unwrap();
    assert_eq!(
        (audio.container.as_str(), audio.codec.as_str()),
        ("FLAC", "FLAC")
    );
    assert_eq!(audio.duration_seconds, Some(1.0));
    assert_eq!(
        (audio.sample_rate, audio.channels, audio.bit_depth),
        (44_100, 1, Some(16))
    );
    assert_eq!(audio.tag_count, 1);
    assert!(audio.bitrate_bps.unwrap() < 16 * 44_100);
}

#[test]
fn the_audio_section_serialises_with_camel_case_keys() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    std::fs::write(&input, wav(8_000, 1, Depth::U8, &signal(Depth::U8, 1, 80))).unwrap();
    let json = serde_json::to_value(inspect(&input, None).unwrap()).unwrap();
    assert_eq!(json["family"], "audio");
    assert_eq!(json["format"], "wav");
    let audio = &json["audio"];
    for key in [
        "container",
        "codec",
        "lossy",
        "durationSeconds",
        "sampleRate",
        "channels",
        "bitDepth",
        "bitrateBps",
        "tagCount",
    ] {
        assert!(audio.get(key).is_some(), "{key}");
    }
    assert_eq!(audio["durationSeconds"], 0.01);
}

#[test]
fn a_damaged_header_is_a_read_failure_when_inspecting() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.flac");
    std::fs::write(&input, b"not flac data at all").unwrap();
    assert_eq!(inspect(&input, None).unwrap_err().kind(), "read-failed");
}
