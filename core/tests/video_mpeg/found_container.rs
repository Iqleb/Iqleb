use iqleb_core::OutputFormat;

use crate::video_audio::found_container;

fn found(source: &str, name: &str) -> Vec<(String, Option<String>)> {
    let to = if source.ends_with(".mkv") {
        OutputFormat::Mp4
    } else {
        OutputFormat::Mkv
    };
    found_container::found(source, name, to)
}

#[test]
fn another_container_under_an_mpeg_name_is_named_in_a_note() {
    for (source, name, declared, holds, key) in [
        (
            "mp4-h264-aac.mp4",
            "a.ts",
            "MPEG-TS",
            "MP4 data (brand 'isom')",
            "MP4",
        ),
        (
            "mp4-h264-aac.mp4",
            "a.mpg",
            "MPEG-PS",
            "MP4 data (brand 'isom')",
            "MP4",
        ),
        ("mkv-h264-flac.mkv", "a.vob", "MPEG-PS", "MKV data", "MKV"),
        (
            "ts-h264-aac-adts.ts",
            "a.mpg",
            "MPEG-PS",
            "MPEG-TS data",
            "MPEG-TS",
        ),
        (
            "mpg-mpeg2-mp2.mpg",
            "a.ts",
            "MPEG-TS",
            "MPEG-PS data",
            "MPEG-PS",
        ),
        (
            "ts-h264-aac-adts.ts",
            "a.mp4",
            "MP4",
            "MPEG-TS data",
            "MPEG-TS",
        ),
    ] {
        let sentence =
            format!("The file is named as {declared} but holds {holds}, so it was read as {key}.");
        assert_eq!(
            found(source, name),
            [(sentence, Some(key.to_owned()))],
            "{source} as {name}"
        );
    }
}

#[test]
fn a_stream_under_its_own_name_gets_no_such_note() {
    for (source, name) in [
        ("ts-h264-aac-adts.ts", "a.ts"),
        ("m2ts-avchd-h264-ac3.m2ts", "a.m2ts"),
        ("ts-h264-aac-adts.ts", "a.mts"),
        ("mpg-mpeg2-mp2.mpg", "a.mpg"),
        ("vob-mpeg2-ac3.vob", "a.vob"),
        ("mp4-h264-aac.mp4", "a.mp4"),
    ] {
        assert!(found(source, name).is_empty(), "{source} as {name}");
    }
}
