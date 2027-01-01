use iqleb_core::{inspect, AudioTag, OutputFormat, MAX_TAG_VALUE_CHARS};

use super::flac_container::with_jpeg_cover;
use super::support::{info_chunk, run, signal, wav, wav_with, Depth};

fn flac_with(dir: &std::path::Path, fields: &[(&[u8; 4], &str)]) -> std::path::PathBuf {
    let input = dir.join("tagged.wav");
    std::fs::write(
        &input,
        wav_with(
            44_100,
            1,
            Depth::S16,
            &[info_chunk(fields)],
            &signal(Depth::S16, 1, 2_000),
        ),
    )
    .unwrap();
    let flac = dir.join("tagged.flac");
    run(&input, &flac, OutputFormat::Flac).unwrap();
    flac
}

fn shown(tags: &[AudioTag]) -> Vec<(&str, &str)> {
    tags.iter()
        .map(|tag| (tag.field, tag.value.as_str()))
        .collect()
}

#[test]
fn a_flac_reports_the_tags_it_holds_under_the_keys_the_keeps_table_uses() {
    let dir = tempfile::tempdir().unwrap();
    let flac = flac_with(
        dir.path(),
        &[
            (b"INAM", "Blue"),
            (b"IART", "Someone"),
            (b"ICRD", "1999-05-01"),
        ],
    );
    let audio = inspect(&flac, None).unwrap().audio.unwrap();
    assert_eq!(
        shown(&audio.tags),
        [("title", "Blue"), ("artist", "Someone"), ("year", "1999")]
    );
    assert_eq!(audio.tag_count, 3);
    let keeps = iqleb_formats::audio_target_keeps(OutputFormat::Flac).unwrap();
    for tag in &audio.tags {
        assert!(keeps.tags.contains(&tag.field), "{}", tag.field);
    }
    let json = serde_json::to_value(&audio).unwrap();
    assert_eq!(
        json["tags"],
        serde_json::json!([
            { "field": "title", "value": "Blue" },
            { "field": "artist", "value": "Someone" },
            { "field": "year", "value": "1999" },
        ])
    );
    assert!(json.get("coverBytes").is_none() && json.get("coverMime").is_none());
}

#[test]
fn every_field_is_reported_in_one_order_with_numbers_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let flac = flac_with(
        dir.path(),
        &[
            (b"ICMT", "a note"),
            (b"IGNR", "Jazz"),
            (b"ITRK", "3/12"),
            (b"IPRD", "The Album"),
            (b"INAM", "Blue"),
        ],
    );
    let audio = inspect(&flac, None).unwrap().audio.unwrap();
    assert_eq!(
        shown(&audio.tags),
        [
            ("title", "Blue"),
            ("album", "The Album"),
            ("track", "3/12"),
            ("genre", "Jazz"),
            ("comment", "a note"),
        ]
    );
}

#[test]
fn a_long_value_is_cut_to_the_bound() {
    let dir = tempfile::tempdir().unwrap();
    let comment = "n".repeat(5_000);
    let flac = flac_with(dir.path(), &[(b"ICMT", &comment)]);
    let audio = inspect(&flac, None).unwrap().audio.unwrap();
    assert_eq!(MAX_TAG_VALUE_CHARS, 200);
    assert_eq!(shown(&audio.tags), [("comment", &*"n".repeat(200))]);
    assert_eq!(audio.tag_count, 1);
}

#[test]
fn a_file_without_tags_has_no_tags_field() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("plain.wav");
    std::fs::write(&input, wav(8_000, 1, Depth::U8, &signal(Depth::U8, 1, 80))).unwrap();
    let info = inspect(&input, None).unwrap();
    assert!(info.audio.as_ref().unwrap().tags.is_empty());
    let json = serde_json::to_value(&info).unwrap();
    let audio = json["audio"].as_object().unwrap();
    let mut keys: Vec<&str> = audio.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "bitDepth",
            "bitrateBps",
            "channels",
            "codec",
            "container",
            "durationSeconds",
            "lossy",
            "sampleRate",
            "tagCount",
        ]
    );
    assert!(json.get("model").is_none());
}

#[test]
fn cover_art_is_reported_by_size_and_type_and_never_as_data() {
    let dir = tempfile::tempdir().unwrap();
    let flac = flac_with(dir.path(), &[(b"INAM", "Blue")]);
    let bytes = std::fs::read(&flac).unwrap();
    let cover: Vec<u8> = (0..1_000_u32).map(|index| (index % 251) as u8).collect();
    let covered = dir.path().join("covered.flac");
    std::fs::write(&covered, with_jpeg_cover(&bytes, &cover)).unwrap();
    let audio = inspect(&covered, None).unwrap().audio.unwrap();
    assert_eq!(audio.cover_bytes, Some(1_000));
    assert_eq!(audio.cover_mime.as_deref(), Some("image/jpeg"));
    assert_eq!(shown(&audio.tags), [("title", "Blue")]);
    let json = serde_json::to_string(&audio).unwrap();
    assert!(
        json.contains(r#""coverBytes":1000,"coverMime":"image/jpeg""#),
        "{json}"
    );
    assert!(json.len() < 600);
}
