use std::collections::BTreeSet;

use iqleb_core::subtitle::Construct;
use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, NoteKind, OutputFormat};
use iqleb_formats::{caption_target_drops, CAPTION_CONSTRUCTS};

use super::support::fixture;

const FIXTURES: [&str; 8] = [
    "basic.srt",
    "features.vtt",
    "aegisub.ass",
    "legacy.ssa",
    "enhanced.lrc",
    "streaming.ttml",
    "youtube.sbv",
    "dvd.sub",
];

const TARGETS: [OutputFormat; 9] = [
    OutputFormat::Srt,
    OutputFormat::Vtt,
    OutputFormat::Ass,
    OutputFormat::Ssa,
    OutputFormat::Lrc,
    OutputFormat::Ttml,
    OutputFormat::Sbv,
    OutputFormat::MicroDvd,
    OutputFormat::PlainText,
];

#[test]
fn the_construct_keys_of_the_table_are_the_keys_the_engine_reports() {
    let keys: Vec<&str> = Construct::ALL.into_iter().map(Construct::key).collect();
    assert_eq!(keys, CAPTION_CONSTRUCTS);
}

#[test]
fn every_dropped_construct_note_agrees_with_the_drops_table() {
    let directory = tempfile::tempdir().unwrap();
    let mut noted = 0;
    for name in FIXTURES {
        let input = fixture(name);
        let present: BTreeSet<String> = inspect(&input, None)
            .unwrap()
            .subtitle
            .expect("a caption inspection")
            .markup
            .into_iter()
            .map(|count| count.key)
            .collect();
        for target in TARGETS {
            if input.extension().unwrap() == target.extension() {
                continue;
            }
            let drops = caption_target_drops(target).expect("a caption target");
            let output = directory
                .path()
                .join(format!("{name}.{}", target.extension()));
            let options = ConvertOptions {
                to: target,
                frame_rate: Some(25.0),
                ..Default::default()
            };
            let report = match convert(&input, &output, &options, |_| {}) {
                Ok(report) => report,
                Err(IqlebError::UnsupportedConversion { .. }) => continue,
                Err(error) => panic!("{name} -> {target:?}: {error}"),
            };
            let dropped: BTreeSet<String> = report
                .note_details
                .iter()
                .filter(|detail| detail.kind == NoteKind::CaptionConstructsDropped)
                .map(|detail| detail.key.clone().expect("a construct key"))
                .collect();
            for key in &dropped {
                assert!(drops.contains(&key.as_str()), "{name} -> {target:?}: {key}");
            }
            for key in &present {
                assert_eq!(
                    dropped.contains(key),
                    drops.contains(&key.as_str()),
                    "{name} -> {target:?}: {key}"
                );
            }
            noted += dropped.len();
        }
    }
    assert!(noted > 20, "{noted}");
}
